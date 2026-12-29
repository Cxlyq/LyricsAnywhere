# LyricsAnywhere Windows 11 Desktop Implementation Spec (Tauri v2 + Svelte 5)

> Language: **English** | [简体中文](windows.zh-CN.md)
> **Prerequisite Reading**: [Cross-Platform Client Bridge Contract](../client-bridge-contract.md) · [Core Contract](../core-contract.md)
> **Target Platform**: **Windows 11** *(shared `desktop/` codebase designed to add Linux cleanly via `platform/linux/` later)*

This document specifies the **desktop directory architecture, Svelte 5 Runes engineering rules, Tauri v2 IPC command/event layer, and Windows 11 OS adapters** (GSMTC, Win32 click-through overlay, Windows Credential Manager).

---

## 1. Technology Stack & Svelte 5 Coding Rules

- **Desktop Runtime**: **Tauri v2** (`desktop/src-tauri`, directly linking `../../core/lyrics-core` and `../../core/lyrics-types` via Cargo path dependencies)
- **WebView Frontend**: **Svelte 5** + **Vite** + **TypeScript** + **Tailwind CSS**
  - Chosen specifically for **lightweight runtime footprint** (zero Virtual DOM, minimal memory/CPU overhead for an always-on 20 Hz floating lyrics overlay).

### 1.1 Mandatory Svelte 5 Engineering Rules (For Humans & Multi-Agent Sessions)

1. **Svelte 5 Runes Only (Strict)**:
   - Use Svelte 5 Runes exclusively: `$state`, `$derived`, `$effect`, `$props`, `$bindable`, and `.svelte.ts` reactive state modules.
   - **Forbidden**: Legacy Svelte 4 syntax (`export let`, `$:` reactive statements, `createEventDispatcher`, `on:click` directives—use `onclick={...}` and callback props instead).
2. **English-Only Source Code**:
   - All comments, TSDoc/JSDoc, logs, and error messages in `desktop/src/` and `desktop/src-tauri/` must be written in English (per [PRD-and-standards.md §3](../PRD-and-standards.md)). User-visible UI copy may be localized via i18n resource files.
3. **20 Hz Overlay Render Isolation**:
   - Never trigger full lyric-list re-renders on every 50 ms `syncTick`. Isolate intra-line progress (`lineProgress`) into fine-grained reactive bindings (e.g., CSS custom property `--line-progress` or a dedicated progress element).
4. **Zero OS Branching in `desktop/src/`**:
   - Frontend code must never hardcode `if (isWindows)` checks. Adapt UI affordances solely via the `capabilities` object inside `DesktopBootstrapState` (e.g., `supportsClickThrough`, `supportsGlobalHotkeys`).

---

## 2. Planned `desktop/` Directory Structure

Windows 11 and future Linux desktop builds share the unified `desktop/` directory; OS-specific Rust code is strictly isolated behind traits under `desktop/src-tauri/src/platform/`.

```text
desktop/
├── package.json
├── tsconfig.json
├── svelte.config.js
├── vite.config.ts                     # Multi-entry build: overlay.html + main.html
├── overlay.html                       # Transparent always-on-top floating lyrics window
├── main.html                          # Main control, settings, asset manager & AI explainer window
├── src/                               # OS-agnostic Svelte 5 frontend (shared by Win11 & Linux)
│   ├── types/
│   │   ├── core.ts                    # Byte-exact TypeScript mirror of core/lyrics-types v1
│   │   └── desktop.ts                 # DesktopBootstrapState, DesktopUiSettings, DesktopEvent
│   ├── bridge/
│   │   ├── client.ts                  # DesktopBridge interface (commands + event subscriptions)
│   │   ├── tauriBridge.ts             # Production Tauri v2 invoke / listen implementation
│   │   └── mockBridge.ts              # Standalone browser mock (simulates play/pause/skip/SSE)
│   ├── state/                         # Svelte 5 `.svelte.ts` rune stores
│   │   ├── playback.svelte.ts         # Active track, syncSnapshot, lyrics/ruby/translation + guards
│   │   ├── explainer.svelte.ts        # Streaming single-line AI explanation state
│   │   ├── settings.svelte.ts         # UI appearance, proxy, LLM profiles, translator, assets
│   │   └── overlay.svelte.ts          # Overlay visibility, click-through lock, capabilities
│   ├── components/
│   │   ├── RubyLine.svelte            # HTML <ruby> Kanji/Furigana + Romaji + Translation renderer
│   │   └── OffsetControls.svelte      # Per-track timing offset nudge controls
│   └── windows/
│       ├── overlay/                   # Floating lyrics window root & layout
│       └── main/                      # Settings tabs, Asset Manager, manual search & AI drawer
└── src-tauri/                         # Standalone Cargo package (keeps root `core/` CI headless)
    ├── Cargo.toml                     # Path-depends on ../../core/lyrics-core & ../../core/lyrics-types
    ├── tauri.conf.json                # Shared desktop window & capability definitions
    ├── tauri.windows.conf.json        # Windows-specific overrides (NSIS/MSI, tray icon)
    └── src/
        ├── main.rs                    # Windows subsystem entry (`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`)
        ├── lib.rs                     # Tauri builder, tray, global shortcuts, plugin registration
        ├── state.rs                   # AppState: Arc<LyricsEngine> + HydrationCache + UiSettings
        ├── commands.rs                # All #[tauri::command] handlers (shared by Win11 & Linux)
        ├── sync_loop.rs               # 20 Hz Sync Ticker + CoreEventListener -> emit + run_track_pipeline
        └── platform/                  # ★ Strict OS isolation layer
            ├── mod.rs                 # Traits: MediaSessionMonitor, OverlayController, SecretStore
            ├── windows/               # [Current focus] Windows 11 implementation
            │   ├── mod.rs
            │   ├── gsmtc.rs           # WinRT GSMTC listener + track-switch dirty-position filter
            │   ├── overlay.rs         # Win32 WS_EX_TRANSPARENT / HWND_TOPMOST click-through
            │   ├── credential_store.rs# Windows Credential Manager (API key vault)
            │   └── paths.rs           # %LOCALAPPDATA% / %APPDATA% StoragePaths resolution
            └── linux/                 # [Stub only] Future MPRIS2 + Wayland/X11 + Secret Service
                └── mod.rs
```

> **Cargo Workspace Boundary**: `desktop/src-tauri` is intentionally kept **outside** the root `Cargo.toml` workspace members list so headless CI (`cargo test --workspace`) on Linux runners never requires desktop GUI libraries (WebView2 / GTK / WebKitGTK). It references `core/lyrics-core` and `core/lyrics-types` directly via relative path dependencies.

---

## 3. Desktop IPC Contract (Tauri Commands & Events)

### 3.1 Tauri Event Channels

| Channel Name | Payload Type | Direction | Description |
| :--- | :--- | :--- | :--- |
| `core-event` | `CoreEvent` (from [client-bridge-contract.md](../client-bridge-contract.md)) | Backend → All WebViews | Forwarded directly from `LyricsEngine`'s `CoreEventListener` |
| `desktop-event` | `DesktopEvent` (below) | Backend → All WebViews | Window lock/visibility changes & cross-window UI settings sync |

```ts
export type DesktopEvent =
  | { event: "overlayStateChanged"; payload: OverlayWindowState }
  | { event: "uiSettingsChanged"; payload: DesktopUiSettings };

export interface OverlayWindowState {
  visible: boolean;
  locked: boolean;       // true => Win32 WS_EX_TRANSPARENT click-through enabled
  alwaysOnTop: boolean;
}

export interface DesktopCapabilities {
  platform: "windows" | "linux";
  supportsClickThrough: boolean;
  supportsGlobalHotkeys: boolean;
  supportsSystemTray: boolean;
}

export interface DesktopUiSettings {
  showFurigana: boolean;
  showRomaji: boolean;
  showTranslation: boolean;
  layoutMode: "singleLine" | "doubleLine";
  fontFamily: string;
  fontSizePx: number;
  furiganaScale: number;          // e.g. 0.48
  activeTextColor: string;
  inactiveTextColor: string;
  strokeColor: string;
  strokeWidthPx: number;
  backgroundOpacity: number;      // 0.0..=1.0
  autoHideWhenPaused: boolean;
  unlockHotkey: string;           // Default: "Ctrl+Alt+L"
  closeBehavior: "hideToTray" | "quit";
  uiLocale: "system" | "zh-CN" | "ja" | "en";
  themeMode: "system" | "light" | "dark";
  ignoredMediaApps: string[];     // e.g. browser processes user wants to ignore
}

export interface LlmProfileView {
  id: string;
  displayName: string;
  kind: LlmKind;
  baseUrl: string;
  model: string;
  temperature: number;
  maxTokens?: number;
  hasApiKey: boolean;             // Secret stays in Windows Credential Manager
  apiKeyMasked?: string;          // e.g. "sk-****8f2a"
}

export interface DesktopBootstrapState {
  schemaVersion: number;
  capabilities: DesktopCapabilities;
  overlay: OverlayWindowState;
  uiSettings: DesktopUiSettings;
  activeTrackFingerprint?: string;
  activeTrack?: TrackIdentity;
  lyrics?: LyricDocument;
  annotation?: AnnotationResult;
  translation?: TranslationResult;
  syncSnapshot?: SyncSnapshot;
}
```

### 3.2 Tauri Commands (`invoke`)

All fallible commands return `Result<T, CoreError>` so frontend error handling stays unified across core and shell errors.

| Category | Command Name | Arguments | Return Type | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **Hydration** | `get_bootstrap_state` | — | `DesktopBootstrapState` | Called on every window mount (`overlay` & `main`) |
| **Sync & Offset** | `adjust_offset` | `{ deltaMs: number }` | `number` | Persists in `userdata.db` and emits `syncTick` |
| | `set_offset` | `{ offsetMs: number }` | `number` | Direct offset set / reset (`0`) |
| **Lyrics** | `refetch_lyrics` | `{ forceRefresh: boolean }` | `LyricDocument` | Re-runs waterfall for active track + re-triggers annotation/translation |
| | `search_lyrics_manual` | `{ query: ManualSearchQuery }` | `LyricsSearchCandidate[]` | Manual keyword fallback search |
| | `select_lyrics_candidate` | `{ track, providerId, candidateId }` | `LyricDocument` | Binds candidate, triggers `tick_sync()` + annotation/translation |
| | `import_manual_lyrics` | `{ track, rawLrc: string }` | `LyricDocument` | Saves to protected `userdata.db`, triggers `tick_sync()` + annotation |
| **AI Services** | `explain_line` | `{ request: ExplainLineRequest }` | `LineExplanation` | Streams via `explainStreamChunk`, resolves with structured card |
| | `cancel_explain` | `{ requestId: string }` | `void` | Cancels in-flight explanation token |
| | `refine_japanese_annotations` | `{ lyricDocId: string }` | `AnnotationResult` | Standalone LLM Ateji pass (for traditional MT / no-translator users) |
| **Assets & Storage** | `list_assets` | — | `AssetDescriptor[]` | Lists dictionaries and current install/RAM state |
| | `download_asset` / `cancel_asset_download` | `{ assetId: string }` | `void` / `boolean` | Proxy-aware resumable download / cancellation |
| | `import_local_asset` | `{ assetId, srcPath: string }` | `void` | Offline SHA-256 verified dictionary import |
| | `load_asset` / `unload_asset` / `uninstall_asset` | `{ assetId: string }` | `void` | Hot load, RAM unload, Windows-safe unload-before-delete |
| | `get_storage_stats` / `clear_cache` | — / `{ scope: CacheScope }` | `StorageStats` / `void` | Disk usage breakdown & granular cache clearing |
| **Config & Secrets** | `get_core_settings_view` | — | Masked config view | Returns proxy, annotator config, `targetLang`, masked LLM/translator views |
| | `update_network_config` / `test_connectivity` | `{ netConfig }` / `{ targetUrl }` | `void` / `number` | Hot-swaps global proxy / probes latency in ms |
| | `update_annotator_config` | `{ annotatorConfig }` | `void` | Updates Romaji style & `enableLlmRefinement`; re-emits active annotation if loaded |
| | `save_llm_profiles` / `save_active_translator` | Profile/Translator input | `void` | Stores secrets in Windows Credential Manager, injects in memory into Core |
| **Window Control** | `update_ui_settings` | `{ settings: DesktopUiSettings }` | `void` | Persists to `data_dir/ui-settings.json` & emits `uiSettingsChanged` |
| | `set_overlay_locked` / `set_overlay_visible` | `{ locked }` / `{ visible }` | `void` | Applies Win32 click-through / visibility & emits `overlayStateChanged` |
| | `open_main_window` | `{ tab?: string }` | `void` | Opens/focuses Main window (e.g., clicking a lyric line to explain or opening settings) |
| | `quit_app` | — | `void` | Gracefully cancels active tasks, releases dictionaries, and exits all windows and system tray |

---

## 4. Windows 11 OS Adapter Specifications (`platform/windows/`)

### 4.1 WinRT GSMTC Media Listener (`gsmtc.rs`)
- Uses the official `windows` crate (`Windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager`).
- Subscribes to `CurrentSessionChanged` and `SessionsChanged`, and on the active session subscribes to `MediaPropertiesChanged`, `TimelinePropertiesChanged`, and `PlaybackInfoChanged`.
- **4-Tier Multi-Player Priority & Ad Filtering** (matching Linux `mpris.rs`):
  1. Actively playing dedicated music app (Spotify, Apple Music, NetEase Cloud Music, QQ Music, KuGou, KuWo, YesPlayMusic, YouTube Music Desktop, foobar2000, MusicBee, AIMP, Tidal, Qobuz, Amazon Music, Windows Media Player, VLC, mpv, etc.)
  2. Actively playing other media app (e.g., Edge, Chrome, Firefox)
  3. Idle/paused dedicated music app (`Paused` > `Stopped`)
  4. Other idle sessions
  - Filters Spotify advertisement entries so they never trigger bogus lyrics lookups.
- **Mandatory Spotify / GSMTC Dirty-Position Guard**:
  - When a track changes on Windows GSMTC, `MediaPropertiesChanged` frequently arrives milliseconds before `TimelinePropertiesChanged`, temporarily reporting the **new track title paired with the previous track's trailing position** (e.g. `position = 240_000ms` with an unchanged `LastUpdatedTime`).
  - Guard rule: whenever `(title, artist)` changes while `LastUpdatedTime` matches the previous track's timestamp (or `position_ms` is within the last few seconds of the old track while `duration_ms` changed), clamp initial `position_ms` to `0` (with current wall-clock `captured_at_ms`) until the fresh `TimelinePropertiesChanged` event arrives.
  - Combined with `MediaSyncEngine`'s 250 ms debounce, this eliminates position jumps on track change.

### 4.2 Win32 Transparent Click-Through Overlay (`overlay.rs`)
- Overlay window is configured frameless (`decorations: false`), transparent (`transparent: true`), non-taskbar (`skipTaskbar: true`), and `alwaysOnTop: true`.
- **Locked (Click-Through) Mode**:
  - Toggles `WS_EX_TRANSPARENT` via Tauri's `window.set_ignore_cursor_events(true)` (backed by Win32 extended window styles) plus `WS_EX_NOACTIVATE` so hovering/clicking never steals focus from full-screen games or editors.
- **Reliable Unlock Mechanisms**:
  1. System Tray menu item (**Unlock Overlay** / **Show Settings** / **Quit**).
  2. Global shortcut (default `Ctrl+Alt+L`, configurable via `tauri-plugin-global-shortcut`).

### 4.3 Windows Credential Manager (`credential_store.rs`)
- Stores LLM API keys, Translator API keys, and custom Proxy credentials in Windows Credential Manager (service namespace `LyricsAnywhere`).
- Non-secret metadata (profile ID, display name, model, base URL, active translator type) lives in `data_dir/settings.json`; secrets are merged in memory on startup and never written to disk in plaintext or returned raw to WebView.

### 4.4 Windows Storage Path Mapping (`paths.rs`)
- `cache_dir`: `%LOCALAPPDATA%\LyricsAnywhere\cache`
- `data_dir`: `%APPDATA%\LyricsAnywhere\data` (also hosts optional live-reloading `custom-overlay.css`)
- `assets_dir`: `%LOCALAPPDATA%\LyricsAnywhere\assets`

### 4.5 System Tray Locale, Single Instance & NSIS Packaging
- **System Tray Locale**: When `uiLocale` is `"system"`, reads the Windows user display language via zero-`unsafe` WinRT `GlobalizationPreferences::Languages()` so tray menu labels automatically match `zh-CN` / `ja` / `en`.
- **Single-Instance Guard**: Registered first via `tauri-plugin-single-instance`; re-launching the shortcut while running or minimized in the tray focuses the existing Main window instead of spawning a conflicting duplicate process.
- **Windows NSIS Installer (`tauri.windows.conf.json`)**:
  - Per-user `currentUser` install mode (no UAC elevation required), GPL-3.0-only license page, `downloadBootstrapper` WebView2 fallback, and English / Simplified Chinese / Japanese installer wizard languages.
  - A post-install NSIS hook (`packaging/windows/installer-hooks.nsh`) writes the chosen wizard language (`en` / `zh-CN` / `ja`) to `%APPDATA%\LyricsAnywhere\data\installer-locale.txt`, which `AppState::new` consumes once on startup so the app UI and system tray open in the exact language picked during installation.
  - Local build command:
    ```powershell
    pnpm --dir desktop tauri build --bundles nsis
    ```
  - Output artifact: `desktop/src-tauri/target/release/bundle/nsis/LyricsAnywhere_<version>_x64-setup.exe`.

---

## 5. Windows 11 Local Development Prerequisites

To build and run `desktop/` on Windows 11:

1. **Node.js 22+ & pnpm** (enabled via `corepack enable`)
2. **Rust stable toolchain (`x86_64-pc-windows-msvc`)** with `rustfmt` and `clippy` components
3. **Microsoft C++ Build Tools (Visual Studio 2022 Build Tools)** with workload **"Desktop development with C++"** (MSVC v143 toolset + Windows 10/11 SDK)
4. **Microsoft Edge WebView2 Runtime** (pre-installed on Windows 11)
