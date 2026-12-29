# LyricsAnywhere

> Language: **English** | [简体中文](README.zh-CN.md)

**A cross-platform floating lyrics overlay and Japanese song learning companion** for **Linux**, **Windows 11**, and **Android 16+** *(planned)*.

Built for anyone who loves singing along to Japanese songs on Spotify or other players without built-in desktop lyrics, Furigana/Romaji, reliable translations, or grammar notes — LyricsAnywhere turns whatever is playing on your device into a lightweight, customizable floating lyrics stage and on-demand Japanese study desk.

---

## Key Features

- **Zero-Friction System Media Sync**: Automatically follows what is playing on your OS — Linux **D-Bus MPRIS2** (Spotify Snap/Flatpak/native, Chromium, Firefox, VLC, etc.) and Windows 11 **WinRT GSMTC** — with monotonic-clock interpolation (`< 20 ms` sync accuracy), track-switch debouncing, and persistent per-track timing offsets (`-0.2s` / `+0.2s`).
- **Offline Japanese Furigana & Romaji**: Powered by pure-Rust **Vibrato** morphological analysis with on-demand **IPADIC / UniDic** dictionaries. Accurately aligns Kanji/okurigana Ruby (`<ruby>`/`<rt>`), generates Modified Hepburn or Kunrei Romaji, and automatically unloads dictionaries from RAM when idle to stay memory-friendly.
- **Whole-Song Contextual Translation & Optional Ateji Refinement**: Translate full songs cohesively via **BYOK LLMs** (Gemini, OpenAI / ChatGPT, DeepSeek, Anthropic, Ollama, OpenRouter, etc.) or traditional translation APIs (**Azure**, **Google Cloud**, **DeepL**, **Custom HTTP**). Optional **LLM Ateji Refinement** corrects artistic/non-standard Kanji readings on top of the offline Vibrato baseline while preserving original lyrics character-for-character.
- **On-Demand AI Line Explainer**: Click any lyric line to get literal & idiomatic translations, key vocabulary (surface, base form, reading, part of speech), grammar breakdowns with JLPT tags, and cultural nuances — complete with surrounding line context and built-in **Test LLM** connectivity checks.
- **True Click-Through Floating Overlay & External CSS Theming**: Borderless translucent desktop overlay with mouse click-through locking, global unlock shortcut (`Ctrl+Alt+L` via XDG Desktop Portal `GlobalShortcuts` on Wayland or native hotkeys on X11/Windows), Light/Dark/System UI themes, `en` / `zh-CN` / `ja` localization, and live hot-reloaded **`custom-overlay.css`** (including staggered double-line or vertical Japanese `writing-mode: vertical-rl` layouts).
- **Proxy-First & Privacy-Clean Storage**: Hot-reloadable Direct / System / HTTP / HTTPS / SOCKS5 proxy across all network calls; API keys stored exclusively in your OS secure keyring (**GNOME Keyring / KWallet** via Secret Service on Linux, **Windows Credential Manager** on Windows — never plaintext on disk); dual SQLite storage separating disposable caches (`cache.db`) from protected user preferences (`userdata.db`).

---

## Platform Status

| Platform | Status | Notes |
| :--- | :--- | :--- |
| **Rust Core (`core/`)** | Released (`core-v0.1.0`) | Shared sync, lyrics waterfall, dual-DB storage, proxy, Vibrato annotator, translator, LLM explainer, UniFFI bindings |
| **Windows 11 Desktop (`desktop/`)** | **Release (`v0.2.0`)** | NSIS installer (`*-setup.exe`), WinRT GSMTC 4-tier priority, Credential Manager, click-through overlay, tray & hotkeys, single-instance guard |
| **Linux Desktop (`desktop/`)** | **Release (`v0.2.0`)** | `.deb` + `.AppImage` + optional standalone GNOME Shell 46–50 Wayland extension |
| **Android 16+ (`android/`)** | Planned | Kotlin + Jetpack Compose + `lyrics-ffi` (UniFFI) |

---

## Installation

Download the latest artifacts from the [GitHub Releases](https://github.com/Cxlyq/LyricsAnywhere/releases) page:

### Windows 11 (NSIS Installer)

1. Download **`LyricsAnywhere_*_x64-setup.exe`** and run it (per-user `currentUser` installation with no UAC/Admin prompt required; supports English, Simplified Chinese, and Japanese wizard languages).
2. Launch **LyricsAnywhere** from the Start Menu or Desktop shortcut. Re-launching while minimized in the System Tray automatically brings the existing window to focus.

### Linux (`.deb` / `.AppImage` & Optional GNOME Extension)

- **Ubuntu / Debian (`.deb`)**:
  ```bash
  sudo apt install ./LyricsAnywhere_*_amd64.deb
  ```
- **Universal Linux (`.AppImage`)**:
  ```bash
  chmod +x LyricsAnywhere_*_amd64.AppImage
  ./LyricsAnywhere_*_amd64.AppImage
  ```
- **Optional: GNOME Wayland Always-on-Top Extension (GNOME Shell 46–50)**:
  Wayland forbids applications from self-elevating above other windows. To keep the main app bundle 100% clean for non-GNOME users (KDE, Hyprland, X11, etc.), the companion GNOME Shell extension is packaged separately (`lyrics-anywhere-overlay@cxlyq.g.gmail.com.shell-extension.zip`):
  ```bash
  gnome-extensions install --force lyrics-anywhere-overlay@cxlyq.g.gmail.com.shell-extension.zip
  gnome-extensions enable lyrics-anywhere-overlay@cxlyq.g.gmail.com

  # Optional: toggle "Always on Top" or "Show on All Workspaces"
  gnome-extensions prefs lyrics-anywhere-overlay@cxlyq.g.gmail.com
  ```

### First-Run Quick Start
1. Open **Assets & Storage** and download a Japanese dictionary (**IPADIC** recommended for lightweight RAM usage, or **UniDic** for higher accuracy) to keep the installer small and enable offline Furigana/Romaji.
2. *(Optional)* Open **Proxy & AI Services** to configure a proxy, add your own LLM API key (click **Test LLM** to verify), and choose a translation provider.
3. Play a song on Spotify, Apple Music, NetEase Cloud Music, QQ Music, or any GSMTC / MPRIS2-compatible player — lyrics, Furigana, Romaji, and translations appear automatically. Press **`Ctrl+Alt+L`** (or use the system tray) to lock/unlock overlay click-through.

---

## Architecture Overview

Built as a **frontend/backend-decoupled Monorepo** powered by a shared Rust core:

- **`core/`** *(completed — tagged `core-v0.1.0`)*: Platform-agnostic Rust core engine
  - `core/lyrics-types`: Shared cross-platform DTOs, configs, error codes, and events (Tauri IPC & Android UniFFI compatible)
  - `core/lyrics-core`: Decoupled domain modules (`net`, `storage`, `lyrics`, `media_sync`, `assets`, `ja_annotator`, `translator`, `llm`) and the `LyricsEngine` orchestration facade
  - `core/lyrics-ffi`: UniFFI binding layer for Android (Kotlin)
  - `core/lyrics-cli`: Headless CLI harness for end-to-end verification and debugging
- **`desktop/`** *(active — Linux & Windows 11)*: Tauri v2 + Svelte 5 + Vite + TypeScript desktop app (`desktop/linux-gnome-extension/` holds the standalone GNOME Shell extension)
- **`android/`** *(planned)*: Kotlin + Jetpack Compose mobile app (Android 16+)

---

## Documentation & Contributor Guide

Before making any code changes, every contributor or agent session **must** read these documents in order:

1. **[docs/PRD-and-standards.md](docs/PRD-and-standards.md)** ([简体中文](docs/PRD-and-standards.zh-CN.md)): Full software requirements, system architecture, platform strategy, coding standards, bilingual docs rule, and Git workflow.
2. **[docs/core-contract.md](docs/core-contract.md)** ([简体中文](docs/core-contract.zh-CN.md)): Core module boundaries, FFI/IPC compatibility rules, and frozen v1 I/O contracts.
3. **[docs/client-bridge-contract.md](docs/client-bridge-contract.md)** ([简体中文](docs/client-bridge-contract.zh-CN.md)): Cross-platform frontend/backend bridge contract, wire schemas, and playback/pause/track-switch sequence models (platform specs: [Linux](docs/platforms/linux.md) · [Windows 11](docs/platforms/windows.md)).
4. **[docs/desktop-ui-guidelines.md](docs/desktop-ui-guidelines.md)** ([简体中文](docs/desktop-ui-guidelines.zh-CN.md)) & **[docs/overlay-css-customization.md](docs/overlay-css-customization.md)** ([简体中文](docs/overlay-css-customization.zh-CN.md)): Desktop visual design guidelines, semantic tokens, and external `custom-overlay.css` theming reference.
5. **[docs/TODO.md](docs/TODO.md)** ([简体中文](docs/TODO.zh-CN.md)): Live milestone checklist, active tasks, and handoff log.

---

## Building from Source

```bash
# 1. Activate Rust toolchain (e.g. rustup or Conda `lyrics-anywhere` env)
conda activate lyrics-anywhere

# 2. Verify Rust Core workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. Verify & launch Desktop app (see docs/platforms/linux.md or windows.md for OS libs)
cd desktop
pnpm install
pnpm check
pnpm tauri dev
```

---

## Third-Party Libraries & Acknowledgments

LyricsAnywhere stands on the shoulders of many great open-source projects and public community services:

- **[Vibrato](https://github.com/daac-tools/vibrato)** (by DAAC Tools) & **[ruzstd](https://github.com/KillingSpark/zstd-rs)**: Fast, pure-Rust MeCab-compatible Japanese morphological tokenizer enabling offline Furigana & Romaji without C++ toolchains, together with the open **IPADIC** and **UniDic** lexical dictionaries.
- **[LRCLIB](https://lrclib.net/)**: Community-driven open synced lyrics database powering our default L2 lyrics provider.
- **[Tauri v2](https://v2.tauri.app/)** & **[Svelte 5](https://svelte.dev/)**: Lightweight native desktop runtime and fine-grained reactive UI framework.
- **[zbus](https://github.com/dbus2/zbus)** & **[keyring-rs](https://github.com/hwchen/keyring-rs)**: Pure-Rust D-Bus (MPRIS2 & XDG Desktop Portal `GlobalShortcuts`) and cross-platform OS credential vault integration.
- **[Tokio](https://tokio.rs/)**, **[reqwest](https://github.com/seanmonstar/reqwest)**, **[rusqlite](https://github.com/rusqlite/rusqlite)**, **[serde](https://serde.rs/)**, **[sysinfo](https://github.com/GuillaumeGomez/sysinfo)**, and **[UniFFI](https://mozilla.github.io/uniffi-rs/)**: Rock-solid Rust async runtime, TLS/proxy HTTP stack, embedded SQLite storage, RAM budget telemetry, and future Android FFI bridge.

---

## License

This project is open source and free for everyone to use under the **GNU General Public License v3.0 (`GPL-3.0-only`)**. Any derivative work distributed based on this project must also be released as open source under the same license. See [LICENSE](LICENSE) for the full text.
