# LyricsAnywhere

> Language: **English** | [简体中文](README.zh-CN.md)

A cross-platform floating lyrics overlay and Japanese song learning companion for **Windows 11**, **mainstream Linux distributions**, and **Android 16+**.

Designed to solve the pain points of listening to Japanese songs on platforms like Spotify (no floating desktop lyrics, no Furigana/Romaji annotations, incomplete translations, and missing lyrics for niche tracks): it listens to system media playback state, performs multi-level lyrics lookup with high-precision timeline sync, annotates Kanji with Furigana & Romaji, translates songs via third-party APIs or LLMs, and provides on-demand LLM grammar and vocabulary breakdowns for any lyric line.

---

## Architecture Overview

Built as a **frontend/backend-decoupled Monorepo** powered by a shared Rust core:

- **`core/`** *(completed — tagged `core-v0.1.0`)*: Platform-agnostic Rust core engine (timeline sync, multi-level lyrics search, dual SQLite storage, unified proxy network layer, large asset lifecycle management, Japanese morphological annotation, third-party translation & LLM line explanation)
  - `core/lyrics-types`: Shared cross-platform DTOs, configs, error codes, and events (Tauri IPC & Android UniFFI compatible)
  - `core/lyrics-core`: Decoupled domain modules and the `LyricsEngine` orchestration facade
  - `core/lyrics-ffi`: UniFFI binding layer for Android (Kotlin)
  - `core/lyrics-cli`: Headless CLI harness for end-to-end verification and debugging
- **`desktop/`** *(active — Windows 11 & Linux ready)*: Tauri v2 + Svelte 5 + Vite + TypeScript desktop app (Windows 11 + Linux `.deb`/`.AppImage` + optional standalone GNOME Shell 46–50 extension)
- **`android/`** *(planned)*: Kotlin + Jetpack Compose mobile app (Android 16+)

---

## Required Reading for Contributors & Multi-Agent Workflows

Before making any code changes, every contributor or agent session **must** read these documents in order:

1. **[docs/PRD-and-standards.md](docs/PRD-and-standards.md)** ([简体中文](docs/PRD-and-standards.zh-CN.md)): Full software requirements, system architecture, platform strategy, coding standards, bilingual docs rule, and Git workflow.
2. **[docs/core-contract.md](docs/core-contract.md)** ([简体中文](docs/core-contract.zh-CN.md)): Core module boundaries, FFI/IPC compatibility rules, and frozen v1 I/O contracts.
3. **[docs/client-bridge-contract.md](docs/client-bridge-contract.md)** ([简体中文](docs/client-bridge-contract.zh-CN.md)): Cross-platform frontend/backend bridge contract, wire schemas, and playback/pause/track-switch sequence models (platform specs: [Windows 11](docs/platforms/windows.md) · [Linux](docs/platforms/linux.md)).
4. **[docs/desktop-ui-guidelines.md](docs/desktop-ui-guidelines.md)** ([简体中文](docs/desktop-ui-guidelines.zh-CN.md)) & **[docs/overlay-css-customization.md](docs/overlay-css-customization.md)** ([简体中文](docs/overlay-css-customization.zh-CN.md)): Desktop visual design guidelines, semantic tokens, and external `custom-overlay.css` theming reference.
5. **[docs/TODO.md](docs/TODO.md)** ([简体中文](docs/TODO.zh-CN.md)): Live milestone checklist, active tasks, and handoff log.

---

## Local Development Environment (Rust via Conda)

```bash
conda activate lyrics-anywhere
rustc --version
cargo --version

# Formatting, linting, and full workspace tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

---

## License

This project is open source and free for everyone to use under the **GNU General Public License v3.0 (`GPL-3.0-only`)**. Any derivative work distributed based on this project must also be released as open source under the same license. See [LICENSE](LICENSE) for the full text.
