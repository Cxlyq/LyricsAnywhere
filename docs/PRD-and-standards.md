# LyricsAnywhere Software Requirements & Engineering Standards

> Language: **English** | [简体中文](PRD-and-standards.zh-CN.md)

This document defines the **complete product requirements, system architecture, platform adaptation strategy, coding/language rules, and Git workflow** for human contributors and multi-agent development sessions. All new features and refactors must comply with these standards.

---

## 1. Product Background & Core Requirements

### 1.1 Problem Statement
Listening to Japanese songs on streaming platforms such as Spotify presents several recurring pain points:
- Kanji lyrics lack **Romaji** and **Hiragana Furigana** annotations, making it hard to sing along or study;
- Japanese-to-Chinese (or other target language) translations are missing or inconsistent;
- Niche Japanese tracks (indie, doujin, ACG, Vocaloid, etc.) often have no lyrics on mainstream streaming apps;
- Spotify provides no native **floating desktop lyrics overlay** (unlike NetEase Cloud Music), preventing users from glancing at lyrics while working.

### 1.2 Six Core Functional Requirements
1. **Media Playback Detection & Lyrics Sync**: Read active track metadata (title, artist, album, duration, playback status, position) from the host OS, fetch lyrics online, and synchronize playback with high precision (including local monotonic clock interpolation and persistent per-track timing offsets).
2. **Third-Party Translation APIs (BYOK)**: Support traditional translation APIs (Azure, Google, DeepL, custom HTTP endpoints) as well as whole-song contextual batch translation via lightweight LLMs; cache results locally to minimize latency and API spend.
3. **Third-Party LLM Line Explanations (BYOK)**: Support mainstream LLMs (Gemini, ChatGPT/OpenAI, DeepSeek, and any OpenAI-compatible or local Ollama endpoint). When a user selects a lyric line, provide **literal/idiomatic translations, key vocabulary breakdowns, grammar points, and colloquial contraction explanations** using surrounding lines as context (with streaming support).
4. **Japanese Furigana & Romaji Annotation**: Offline morphological analysis generating Kanji-aligned Furigana (never covering okurigana) and Modified Hepburn Romaji, plus optional LLM refinement to correct artistic lyric readings (Ateji).
5. **Floating Lyrics Overlay**: Frameless transparent always-on-top overlay with text stroke/shadow readability, click-through / touch-passthrough locking, and reliable unlock mechanisms.
6. **Cross-Platform Targets**:
   - **Windows 11** (WinRT GSMTC + Win32 transparent click-through overlay)
   - **Mainstream Linux Distributions** (e.g., Ubuntu: D-Bus MPRIS2 + dual X11/Wayland support including `wlr-layer-shell` and GNOME Wayland fallback/top-bar extension)
   - **Android 16+ (API 36+)** (`NotificationListenerService` + `MediaController` + lightweight native `WindowManager` overlay + compliant Foreground Service)

### 1.3 Mandatory Non-Functional Requirements
- **Global Proxy Mode**: Every outbound network request (lyrics search, asset download, translation, LLM) must route through a single unified network layer supporting `Direct`, `System`, `HTTP`, `HTTPS`, and `SOCKS5` proxies with live hot-reloading.
- **OS-Compliant Storage Separation**: Strictly separate disposable caches (`cache_dir`) from protected persistent user data (`data_dir`) so Android's system **"Clear Cache"** button cleanly wipes caches without erasing user offsets, manual `.lrc` imports, or preferences.
- **Manageable Large Assets**: Keep the app binary lean. Large downloadable assets (e.g., `vibrato` + UniDic Japanese dictionaries) must be managed by an independent asset lifecycle module allowing the frontend to download (via proxy + SHA-256 verification), hot-load, **unload to reclaim RAM**, and safely uninstall from disk.

---

## 2. System Architecture

### 2.1 Technology Stack
- **Core Engine (`core/`)**: Rust (`tokio`, `reqwest`, `rusqlite`, `serde`, `vibrato`, `uniffi`)
- **Desktop Shell (`desktop/`, active)**: Tauri v2 (Rust + **Svelte 5** + Vite + TypeScript, chosen for lightweight runtime footprint and native HTML `<ruby>` Furigana layout; OS adapters isolated under `desktop/src-tauri/src/platform/`)
- **Android Shell (`android/`, planned)**: Kotlin + Jetpack Compose (invoking `core` via UniFFI, rendering overlays with lightweight native Android Views/Compose)

### 2.2 Monorepo Layout

```text
LyricsAnywhere/
├── Cargo.toml                         # Rust Workspace root
├── README.md / README.zh-CN.md        # Bilingual entry point
├── docs/
│   ├── PRD-and-standards.md           # This document (English)
│   ├── PRD-and-standards.zh-CN.md     # Synchronized Simplified Chinese version
│   ├── core-contract.md               # Core module boundaries & v1 I/O contracts (English)
│   ├── core-contract.zh-CN.md         # Synchronized Simplified Chinese version
│   ├── client-bridge-contract.md      # Universal client bridge contract & sequence models (English)
│   ├── client-bridge-contract.zh-CN.md# Synchronized Simplified Chinese version
│   ├── platforms/
│   │   ├── windows.md                 # Windows 11 Tauri v2 + Svelte 5 spec (English)
│   │   └── windows.zh-CN.md           # Synchronized Simplified Chinese version
│   ├── TODO.md                        # Live milestone tracker & handoff log (English)
│   └── TODO.zh-CN.md                  # Synchronized Simplified Chinese version
├── core/
│   ├── lyrics-types/                  # Shared DTOs, configs, errors, events (zero heavy deps)
│   ├── lyrics-core/                   # Decoupled domain modules & LyricsEngine facade
│   ├── lyrics-ffi/                    # UniFFI binding layer for Android
│   └── lyrics-cli/                    # Headless CLI integration/verification harness
├── desktop/                           # Active: Tauri v2 + Svelte 5 desktop app (Win11 first, Linux ready)
├── android/                           # Planned: Kotlin Compose app (Android 16+)
└── .github/workflows/                 # CI workflows
```

### 2.3 Dual-DB & Three-Directory Storage Standard (Dependency Injection)
Core **never** guesses OS paths. Platform shells inject `StoragePaths` at startup:

| Path Slot | Android 16+ | Linux (XDG) | Windows 11 | Contents |
| :--- | :--- | :--- | :--- | :--- |
| `cache_dir` | `context.cacheDir` | `$XDG_CACHE_HOME/LyricsAnywhere` | `%LOCALAPPDATA%\LyricsAnywhere\cache` | `cache.db` (remote lyrics, translations, annotations, explanations) & temporary `.part` files |
| `data_dir` | `context.filesDir` | `$XDG_DATA_HOME/LyricsAnywhere` | `%APPDATA%\LyricsAnywhere\data` | `userdata.db` (manual `.lrc` imports, per-track `offset_ms`, provider bindings, bookmarks) |
| `assets_dir` | `context.noBackupFilesDir/assets` | `$XDG_DATA_HOME/LyricsAnywhere/assets` | `%LOCALAPPDATA%\LyricsAnywhere\assets` | Downloadable large assets (e.g., UniDic dictionaries) managed from the UI |

> **Security Boundary**: API keys and secrets are stored exclusively by platform shells in OS secure storage (Windows Credential Manager / Linux Secret Service / Android Keystore) and injected in memory at runtime. Core **must never** persist raw API keys into logs or SQLite caches.

---

## 3. Coding, Language & Documentation Standards

1. **English-Only Source Code (Mandatory)**:
   - Every source code file (`*.rs`, future `*.ts`, `*.kt`, scripts, CI files) **must use English exclusively** for all comments, doc comments (`///`, `//!`), log messages, error strings, and assertion/panic messages.
   - Non-English strings are permitted *only* as test data fixtures (e.g., sample Japanese lyrics) or brief linguistic examples inside English doc comments.
2. **Synchronized Bilingual Documentation (Mandatory)**:
   - Every Markdown document (`README` and all files under `docs/`) **must maintain synchronized English (`*.md`) and Simplified Chinese (`*.zh-CN.md`) versions** with language switcher links at the top.
   - Any commit updating a specification, contract, or `TODO` item must update **both** language versions in the same commit.
3. **Strict Module Decoupling**:
   - External capabilities (lyrics providers, translators, LLMs, storage, dictionary loaders) are abstracted behind traits. Business modules must never bypass public contracts to couple to internals.
   - No module may instantiate a raw `reqwest::Client`; all outbound HTTP traffic must go through `net::NetClient`.
4. **No Panics in Library Code**:
   - Production code in `lyrics-types`, `lyrics-core`, and `lyrics-ffi` must not use `.unwrap()` or `.expect()` (unit tests excepted); all fallible paths must return `CoreResult<T>`.
5. **Cancellation & Race Safety**:
   - Long-running async operations must accept a `CancellationToken` so rapid track skips or user cancellations immediately abort stale tasks.
6. **Pre-Commit Verification Gate**:
   - **Core (`core/`)**:
     ```bash
     cargo fmt --all -- --check
     cargo clippy --workspace --all-targets -- -D warnings
     cargo test --workspace
     ```
   - **Desktop (`desktop/`, enforced by `.github/workflows/desktop-ci.yml`)**:
     ```bash
     pnpm --dir desktop check
     pnpm --dir desktop build
     cargo fmt --manifest-path desktop/src-tauri/Cargo.toml -- --check
     cargo clippy --manifest-path desktop/src-tauri/Cargo.toml --all-targets -- -D warnings
     cargo test --manifest-path desktop/src-tauri/Cargo.toml
     ```

---

## 4. Git Repository & Branch Management Rules

### 4.1 Monorepo & Branching Policy
- **Unified Monorepo with Directory Isolation**: `core`, `desktop`, and `android` live together in `LyricsAnywhere` so DTO contract updates remain atomic across all platforms. **Never** use separate long-lived branches to isolate different modules or platforms.
- **Single Long-Lived Trunk (`main`)**: `main` must always compile and pass all tests. Never commit half-finished work directly onto `main`.
- **Traceable Task Branches (Push & Retain)**: Branch off `main` for each task/sub-module, push the development branch to GitHub (`git push -u origin <branch>`), merge back into `main` with `--no-ff` after passing all checks, and **retain the development branch on GitHub** (do not delete after merge) so every branch and merge history remains fully traceable.

### 4.2 Branch Naming Convention
Format: `<type>/<scope>-<short-desc>`
- `feat/core-net-proxy`, `feat/core-storage-dual-db`, `feat/core-lyrics-lrclib`, `feat/core-media-sync`, `feat/core-assets-manager`, `feat/core-ja-annotator`, `feat/core-ai-services`
- `fix/core-<issue>`, `refactor/core-<target>`, `docs/<topic>`

### 4.3 Commit Message Convention (Conventional Commits)
Format: `<type>(<scope>): <imperative English summary>`
- Allowed `type`: `feat`, `fix`, `refactor`, `perf`, `test`, `docs`, `chore`, `build`, `ci`
- Standard `scope`: `repo`, `core/types`, `core/net`, `core/storage`, `core/lyrics`, `core/sync`, `core/assets`, `core/ja`, `core/translator`, `core/llm`, `core/facade`, `core/ffi`, `core/cli`, `desktop`, `android`

### 4.4 Release Tags
Component-scoped semantic tags:
- Core milestones: `core-v0.1.0`, `core-v0.2.0`, …
- Clients: `desktop-v0.1.0`, `android-v0.1.0`

---

## 5. Multi-Agent & Multi-Turn Collaboration Protocol

1. **Read Before Coding**: Always read `docs/TODO.md` (active phase & handoff notes) and `docs/core-contract.md` (exact module I/O) before editing code.
2. **Contract First**: Any change to public DTOs or events must update `core/lyrics-types` and both language versions of `docs/core-contract` first.
3. **Small Verified Commits**: Run `fmt` + `clippy` + `test`, update both `docs/TODO.md` and `docs/TODO.zh-CN.md` (checkboxes + handoff log), and commit following Conventional Commits.
4. **Consistent Local Environment**: Use the dedicated Conda environment `lyrics-anywhere` (`conda activate lyrics-anywhere`).

---

## 6. Open-Source License

LyricsAnywhere is licensed under the **GNU General Public License v3.0 (`GPL-3.0-only`)** (see [LICENSE](../LICENSE)):
- Free for everyone to use, study, modify, and redistribute.
- Strong copyleft: any distributed derivative work based on this project must also open-source its corresponding source code under GPLv3.
