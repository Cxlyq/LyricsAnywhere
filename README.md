# 🎵 LyricsAnywhere

> 🌐 Language: **English** | [简体中文](README.zh-CN.md)

**A cross-platform floating lyrics overlay and Japanese song learning companion** for **Windows 11**, **Linux**, and **Android 16+** *(planned)*. ✨

Ever been vibing to a Japanese track on Spotify wishing you had floating desktop lyrics, Furigana & Romaji so you could actually sing along, a translation that makes sense, and an instant grammar breakdown for that one poetic line? **LyricsAnywhere** quietly listens to whatever is playing on your machine and turns your desktop into a sleek, click-through lyrics stage and on-demand language study desk. 🎧🗾

---

## ✨ Key Features

- 🎶 **Zero-Friction System Media Sync**: Automatically follows what is playing on your OS — Windows 11 **WinRT GSMTC** (4-tier multi-player priority + Spotify ad filtering) and Linux **D-Bus MPRIS2** (Spotify Snap/Flatpak/native, Chromium, Firefox, VLC, etc.) — with monotonic-clock interpolation (`< 20 ms` sync accuracy), track-switch debouncing, and persistent per-track timing offsets (`-0.2s` / `+0.2s`).
- 🗾 **Offline Japanese Furigana & Romaji**: Powered by pure-Rust **Vibrato** morphological analysis with on-demand **IPADIC / UniDic** dictionaries. Accurately aligns Kanji/okurigana Ruby (`<ruby>`/`<rt>`), generates Modified Hepburn or Kunrei Romaji, and automatically unloads dictionaries from RAM when idle to stay feather-light.
- 🌍 **Whole-Song Contextual Translation & Optional Ateji Refinement**: Translate full songs cohesively via **BYOK LLMs** (Gemini, OpenAI / ChatGPT, DeepSeek, Anthropic, Ollama, OpenRouter, etc.) or traditional translation APIs (**Azure**, **Google Cloud**, **DeepL**, **Custom HTTP**). Optional **LLM Ateji Refinement** fixes artistic/non-standard Kanji readings on top of the offline Vibrato baseline while preserving original lyrics character-for-character.
- 🧠 **On-Demand AI Line Explainer & Right-Click Corrections**: Click any lyric line for literal & idiomatic translations, key vocabulary, JLPT grammar breakdowns, and cultural nuances — or right-click any line to hand-correct lyric text, Furigana, Romaji, or translations (saved permanently in `userdata.db`).
- 🪟 **True Click-Through Floating Overlay & Customizable UI**: Borderless translucent desktop overlay with mouse click-through locking, global unlock shortcut (`Ctrl+Alt+L` via XDG Desktop Portal `GlobalShortcuts` on Wayland or native hotkeys on X11/Windows), collapsible icon-rail sidebar, Light/Dark/System modes with 7 accent color presets, `en` / `zh-CN` / `ja` localization, single-instance focus guard, and live hot-reloaded **`custom-overlay.css`** (including vertical Japanese `writing-mode: vertical-rl` layouts!).
- 🔐 **Proxy-First & Privacy-Clean Storage**: Hot-reloadable Direct / System / HTTP / HTTPS / SOCKS5 proxy across all network calls; API keys stored exclusively in your OS secure keyring (**Windows Credential Manager** / **GNOME Keyring & KWallet** — never plaintext on disk); dual SQLite storage separating disposable caches (`cache.db`) from protected user preferences (`userdata.db`).

---

## 📦 Platform Status

| Platform | Status | Highlights |
| :--- | :--- | :--- |
| 🦀 **Rust Core (`core/`)** | ✅ Released (`core-v0.2.0`) | Timeline sync, multi-level + custom HTTP lyrics waterfall, dual-DB v3 storage (manual lyrics & user corrections), proxy, Vibrato annotator, translator, LLM explainer, UniFFI bindings |
| 🪟 **Windows 11 Desktop (`desktop/`)** | ✅ **Released (`v0.3.0`)** | Zero-UAC NSIS installer (`*-setup.exe` with EN/ZH/JA wizard-to-app locale sync), WinRT GSMTC 4-tier priority, Credential Manager, custom `.lrc` import, custom lyrics sources, right-click corrections, 7 accent themes |
| 🐧 **Linux Desktop (`desktop/`)** | ✅ **Released (`v0.3.0`)** | `.deb` + `.AppImage` + optional standalone GNOME Shell 46–50 Wayland extension |
| 🤖 **Android 16+ (`android/`)** | 🧭 Planned | Kotlin + Jetpack Compose + `lyrics-ffi` (UniFFI) |

---

## 🗺️ Roadmap & TODO

Here is what we are building next (roughly ordered from nearest releases to long-term milestones — see [docs/TODO.md](docs/TODO.md) for the full developer breakdown):

- [x] 📄 **Custom Lyrics Import UI**: Import your own `.lrc` / plain-text lyrics directly in the app (with clear song title & artist binding, live parse preview, and Saved Lyrics management) so niche tracks or fan transcriptions work effortlessly offline.
- [x] 🔌 **Custom Third-Party Lyrics Providers & Priority Ordering**: Add your own HTTP lyrics APIs, reorder provider priority freely alongside LRCLIB, and follow the open [Custom Lyrics Provider Spec](docs/lyrics-provider-spec.md) to adapt any non-standard source locally.
- [x] ✏️ **Right-Click Lyric Corrections**: Right-click any lyric line in **Lyrics** to hand-edit lyric text, Furigana, Romaji, or translations — saved safely in `userdata.db` and prioritized automatically on every future play.
- [ ] 🌐 **Expanded Multi-Language Learning *(Long-Term)***: Bidirectional **Chinese ↔ Japanese ↔ English** translation, smart source-language routing, and broader language-learning aids beyond Japanese.
- [ ] 🤖 **Android 16+ App *(Long-Term)***: Native Kotlin + Jetpack Compose mobile client sharing the exact same Rust core with lightweight system floating lyrics.

---

## 🚀 Installation

Download the latest release from [GitHub Releases](https://github.com/Cxlyq/LyricsAnywhere/releases):

### 🪟 Windows 11 (NSIS Installer)

1. Download **`LyricsAnywhere_*_x64-setup.exe`** and run it (per-user `currentUser` installation with no UAC/Admin prompt required; your chosen installer language — English, Simplified Chinese, or Japanese — automatically carries over to the app on first launch).
2. Launch **LyricsAnywhere** from the Start Menu or Desktop shortcut. Re-launching while minimized in the System Tray automatically brings the existing window to focus.

### 🐧 Linux (`.deb` / `.AppImage` & Optional GNOME Extension)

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

### ⚡ First-Run Quick Start
1. Open **Storage** and download a Japanese dictionary (**IPADIC** recommended for lightweight RAM usage, or **UniDic** for higher accuracy) to keep the installer tiny and unlock offline Furigana/Romaji.
2. *(Optional)* Open **Services** to configure a proxy, custom lyrics sources, LLM API key (click **Test** to verify), and translation provider.
3. Hit play on Spotify, Apple Music, NetEase Cloud Music, QQ Music, or any GSMTC / MPRIS2-compatible player — lyrics, Furigana, Romaji, and translations appear automatically! Press **`Ctrl+Alt+L`** (or use the system tray) to toggle overlay click-through lock. 🎉

---

## 🏗️ Architecture Overview

Built as a **frontend/backend-decoupled Monorepo** powered by a shared Rust core:

- **`core/`** *(released — tagged `core-v0.2.0`)*: Platform-agnostic Rust core engine
  - `core/lyrics-types`: Shared cross-platform DTOs, configs, error codes, and events (Tauri IPC & Android UniFFI compatible)
  - `core/lyrics-core`: Decoupled domain modules (`net`, `storage`, `lyrics`, `media_sync`, `assets`, `ja_annotator`, `translator`, `llm`) and the `LyricsEngine` orchestration facade
  - `core/lyrics-ffi`: UniFFI binding layer for Android (Kotlin)
  - `core/lyrics-cli`: Headless CLI harness for end-to-end verification and debugging
- **`desktop/`** *(released `v0.3.0` — Windows 11 & Linux)*: Tauri v2 + Svelte 5 + Vite + TypeScript desktop app (`desktop/linux-gnome-extension/` holds the standalone GNOME Shell extension)
- **`android/`** *(planned)*: Kotlin + Jetpack Compose mobile app (Android 16+)

---

## 📚 Documentation & Contributor Guide

Before making any code changes, every contributor or agent session **must** read these documents in order:

1. **[docs/PRD-and-standards.md](docs/PRD-and-standards.md)** ([简体中文](docs/PRD-and-standards.zh-CN.md)): Full software requirements, system architecture, platform strategy, coding standards, bilingual docs rule, and Git workflow.
2. **[docs/core-contract.md](docs/core-contract.md)** ([简体中文](docs/core-contract.zh-CN.md)): Core module boundaries, FFI/IPC compatibility rules, and frozen v1 I/O contracts.
3. **[docs/client-bridge-contract.md](docs/client-bridge-contract.md)** ([简体中文](docs/client-bridge-contract.zh-CN.md)): Cross-platform frontend/backend bridge contract, wire schemas, and playback/pause/track-switch sequence models (platform specs: [Windows 11](docs/platforms/windows.md) · [Linux](docs/platforms/linux.md)).
4. **[docs/desktop-ui-guidelines.md](docs/desktop-ui-guidelines.md)** ([简体中文](docs/desktop-ui-guidelines.zh-CN.md)), **[docs/overlay-css-customization.md](docs/overlay-css-customization.md)** ([简体中文](docs/overlay-css-customization.zh-CN.md)), & **[docs/lyrics-provider-spec.md](docs/lyrics-provider-spec.md)** ([简体中文](docs/lyrics-provider-spec.zh-CN.md)): Desktop visual guidelines, external `custom-overlay.css` theming, and Custom Lyrics Provider HTTP Protocol v1 spec.
5. **[docs/TODO.md](docs/TODO.md)** ([简体中文](docs/TODO.zh-CN.md)): Live milestone checklist, detailed developer roadmap, and handoff log.

---

## 🛠️ Building from Source

### 1. Prerequisites
- **Rust toolchain (`>= 1.85`)** with `rustfmt` & `clippy` (choose either standard `rustup` or Conda):
  - **Option A — `rustup` (Recommended)**:
    ```bash
    # Linux / macOS (on Windows, download rustup-init.exe from https://rustup.rs/)
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
    source "$HOME/.cargo/env"
    rustup component add rustfmt clippy
    ```
  - **Option B — Conda (`conda-forge`)**:
    ```bash
    conda create -n lyrics-anywhere -c conda-forge rust -y
    conda activate lyrics-anywhere
    ```
- **Node.js 22+ LTS & pnpm 12+** (e.g. `corepack enable && corepack prepare pnpm@latest --activate`)
- **Platform native dependencies**: see [docs/platforms/windows.md](docs/platforms/windows.md) (MSVC Build Tools + WebView2) or [docs/platforms/linux.md](docs/platforms/linux.md) (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `libdbus-1-dev`, `libsecret-1-dev`, etc.).

### 2. Verify & Run

```bash
# 1. Verify Rust Core workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 2. Verify & launch Desktop app
cd desktop
pnpm install
pnpm check
pnpm tauri dev
```

---

## 🙏 Third-Party Libraries & Acknowledgments

LyricsAnywhere stands on the shoulders of many great open-source projects and public community services:

- **[Vibrato](https://github.com/daac-tools/vibrato)** (by DAAC Tools) & **[ruzstd](https://github.com/KillingSpark/zstd-rs)**: Fast, pure-Rust MeCab-compatible Japanese morphological tokenizer enabling offline Furigana & Romaji without C++ toolchains, together with the open **IPADIC** and **UniDic** lexical dictionaries.
- **[LRCLIB](https://lrclib.net/)**: Community-driven open synced lyrics database powering our default L2 lyrics provider.
- **[Tauri v2](https://v2.tauri.app/)** & **[Svelte 5](https://svelte.dev/)**: Lightweight native desktop runtime and fine-grained reactive UI framework.
- **[zbus](https://github.com/dbus2/zbus)** & **[keyring-rs](https://github.com/hwchen/keyring-rs)**: Pure-Rust D-Bus (MPRIS2 & XDG Desktop Portal `GlobalShortcuts`) and cross-platform OS credential vault integration.
- **[Tokio](https://tokio.rs/)**, **[reqwest](https://github.com/seanmonstar/reqwest)**, **[rusqlite](https://github.com/rusqlite/rusqlite)**, **[serde](https://serde.rs/)**, **[sysinfo](https://github.com/GuillaumeGomez/sysinfo)**, and **[UniFFI](https://mozilla.github.io/uniffi-rs/)**: Rock-solid Rust async runtime, TLS/proxy HTTP stack, embedded SQLite storage, RAM budget telemetry, and future Android FFI bridge.

---

## 📄 License

This project is open source and free for everyone to use under the **GNU General Public License v3.0 (`GPL-3.0-only`)**. Any derivative work distributed based on this project must also be released as open source under the same license. See [LICENSE](LICENSE) for the full text.
