# LyricsAnywhere Linux Desktop Setup, Adaptation & Packaging Spec

> Language: **English** | [简体中文](linux.zh-CN.md)
> **Prerequisite Reading**: [Cross-Platform Client Bridge Contract](../client-bridge-contract.md) · [Windows 11 Desktop Spec](windows.md) · [Custom Overlay CSS Guide](../overlay-css-customization.md)
> **Reference Environment**: **Ubuntu 24.04 / 26.04 LTS (`x86_64`, GNOME Wayland & X11)** *(Tauri v2 + Svelte 5 shared `desktop/` codebase)*

This document covers the **Linux local development environment**, the **implemented Linux OS adapters** under `desktop/src-tauri/src/platform/linux/`, the **optional standalone GNOME Shell extension**, and **`.deb` / `.AppImage` packaging & release workflows**.

---

## 1. Ubuntu 24.04 / 26.04 LTS (`x86_64`) Development Environment

### 1.1 Frontend-Only Development (Svelte 5 + Vite + Mock Bridge)
If you are only iterating on UI components (`desktop/src/`) using `mockBridge.ts` in a browser (`pnpm dev`), you only need **Node.js 22+ LTS** and **pnpm**:

```bash
# 1. Install Node.js 22 LTS (recommended via nvm or NodeSource)
curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.40.3/install.sh | bash
source ~/.bashrc
nvm install 22
nvm use 22

# 2. Enable pnpm via Corepack (or install globally via npm)
corepack enable
corepack prepare pnpm@latest --activate

# 3. Verify & start standalone frontend dev server
node -v
pnpm -v
cd desktop
pnpm install
pnpm dev
# Open http://localhost:1420/overlay.html (Floating Overlay)
#   or http://localhost:1420/main.html    (Settings & AI Explainer)
```

### 1.2 Full Desktop Build & Packaging (Tauri v2 + Rust Core)
To compile, test, or bundle the native Tauri v2 desktop application (`pnpm tauri dev` / `pnpm tauri build`) on **Ubuntu 24.04 / 26.04 LTS (`x86_64`)**, install the WebKit2GTK 4.1 system dependencies, packaging utilities, and Rust toolchain:

```bash
# 1. Tauri v2 & packaging system libraries (Ubuntu 24.04+ / 26.04 LTS uses WebKit2GTK 4.1)
sudo apt update
sudo apt install -y \
  build-essential \
  pkg-config \
  curl \
  wget \
  file \
  libssl-dev \
  libgtk-3-dev \
  libglib2.0-bin \
  libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  libxdo-dev \
  libdbus-1-dev \
  libsecret-1-dev \
  patchelf \
  zip \
  xdg-utils

# 2. Rust toolchain (via rustup, or activate the project's Conda `lyrics-anywhere` env)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
source "$HOME/.cargo/env"
rustup component add rustfmt clippy

# 3. Verify workspace + desktop checks (cap -j on <= 16 GiB RAM machines)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

cd desktop
pnpm check
pnpm build
pnpm tauri dev
```

> **Notes for Ubuntu 24.04 / 26.04 LTS**:
> - **WebKit2GTK 4.1**: Ubuntu 24.04/26.04 dropped `libwebkit2gtk-4.0-dev`. Tauri v2 natively targets `libwebkit2gtk-4.1-dev` (`libsoup3`).
> - **Wayland WebKitGPU Tip**: If you experience blank/black transparent overlay rendering on NVIDIA + Wayland under WebKitGTK, test with `WEBKIT_DISABLE_DMABUF_RENDERER=1 lyrics-anywhere-desktop`.
> - **GLIBC Portability**: Binaries compiled on Ubuntu 26.04 LTS target a newer `glibc`; official release `.deb`/`.AppImage` packages are built in GitHub Actions on `ubuntu-24.04` for broad compatibility across Ubuntu 24.04+ and Debian/Ubuntu derivatives.

---

## 2. Shared Code vs. Implemented Linux OS Adapters

The Svelte 5 frontend (`desktop/src/`) and Tauri command/sync layer (`desktop/src-tauri/src/{commands,state,sync_loop,config_store,custom_css}.rs`) are **100% shared** with Windows 11. Linux-specific integrations live strictly under `desktop/src-tauri/src/platform/linux/` (100% safe Rust under `#![forbid(unsafe_code)]`):

| Capability | Implementation (`desktop/src-tauri/src/platform/linux/`) | Notes |
| :--- | :--- | :--- |
| **Storage Paths** | `storage.rs` (`$XDG_CACHE_HOME`, `$XDG_DATA_HOME`) | Separates cache (`cache.db`), user data (`userdata.db`, `config.json`, `custom-overlay.css`), and Vibrato dictionaries (`assets/`). |
| **Media Session** | `mpris.rs` (pure-Rust `zbus 5` D-Bus **MPRIS2**) | Multi-player priority, `ignored_media_apps` filter, Spotify Snap `/com/spotify/ad/` ad filter, `i64`/`u64` `mpris:length` handling, drift-aware reconciliation, and track-switch `DirtyPositionGuard`. |
| **Secret Store** | `credential_store.rs` (`keyring 3` `sync-secret-service` + `crypto-rust`) | Stores LLM & translator API keys in GNOME Keyring or KWallet (`org.freedesktop.secrets`); `config.json` never writes secrets in plaintext. |
| **Overlay Click-Through** | `overlay.rs` (GTK3 `GtkWidget` + child WebView empty `cairo::Region`) | Persistently applies an empty input shape on widgets with native windows (re-applied on overlay re-show) so locked click-through works reliably on Wayland & X11. |
| **Global Unlock Shortcut** | `portal_shortcuts.rs` (pure-Rust `zbus` XDG Desktop Portal `GlobalShortcuts`) | Calls `Registry.Register("org.lyricsanywhere.desktop")`, reuses `ListShortcuts` silently on subsequent launches, and triggers `Ctrl+Alt+L` lock/unlock on GNOME Wayland / KDE Plasma 6 / Hyprland. Falls back to Tauri X11 global shortcut on X11 sessions. |
| **GNOME Wayland Always-on-Top** | Companion GNOME Shell 46–50 extension (`desktop/linux-gnome-extension/lyrics-anywhere-overlay@cxlyq.g.gmail.com/`) | Packaged **separately** from the app bundle; automatically applies `make_above()` to `LyricsAnywhere Overlay` and exposes live-toggleable `keep-above` and `keep-on-all-workspaces` (`stick()`) switches in Extension Preferences. |
| **External Custom Overlay CSS** | Shared `custom_css.rs` (`$XDG_DATA_HOME/LyricsAnywhere/custom-overlay.css`) | 2 s live hot-reload; see [Custom Overlay CSS Guide](../overlay-css-customization.md). |

---

## 3. Packaging & Release (`.deb`, `.AppImage` & Standalone GNOME Extension)

### 3.1 Clean Separation Policy
- The main application packages (`.deb` and `.AppImage`) contain **only** the LyricsAnywhere binary, icons, and standard XDG `.desktop` entries — **zero** GNOME Shell extension files or Vibrato dictionaries are bundled inside.
- `.deb` installs two `.desktop` entries:
  - `/usr/share/applications/LyricsAnywhere.desktop`: visible launcher in the system App Grid (`StartupWMClass=lyrics-anywhere-desktop`).
  - `/usr/share/applications/org.lyricsanywhere.desktop.desktop`: hidden (`NoDisplay=true`) portal registration entry matching `org.lyricsanywhere.desktop` so XDG Desktop Portal `GlobalShortcuts` works cleanly without duplicating the App Grid icon or leaving stale files in `~/.local/share/applications/`.
- Japanese dictionaries (IPADIC / UniDic) are downloaded on demand inside **Assets & Storage** to keep installers small.

### 3.2 Building Locally on Linux

```bash
# Build local .deb package (cap Cargo jobs on 14–16 GiB RAM machines)
CARGO_BUILD_JOBS=2 pnpm --dir desktop tauri build --bundles deb

# Inspect generated .deb metadata and file tree
dpkg-deb -I desktop/src-tauri/target/release/bundle/deb/LyricsAnywhere_*_amd64.deb
dpkg-deb -c desktop/src-tauri/target/release/bundle/deb/LyricsAnywhere_*_amd64.deb

# Install & verify locally on Ubuntu / Debian
sudo apt install ./desktop/src-tauri/target/release/bundle/deb/LyricsAnywhere_*_amd64.deb

# (Optional) Build standalone GNOME Shell extension archive
./desktop/linux-gnome-extension/pack.sh /tmp/la-release
```

### 3.3 Optional GNOME Shell Extension Installation (GNOME Wayland 46–50)
On GNOME Wayland, Wayland forbids clients from self-elevating above other windows. Install the standalone companion extension from the GitHub Release archive (or from source via `./desktop/linux-gnome-extension/install.sh`):

```bash
gnome-extensions install --force lyrics-anywhere-overlay@cxlyq.g.gmail.com.shell-extension.zip
gnome-extensions enable lyrics-anywhere-overlay@cxlyq.g.gmail.com

# Open Preferences to toggle "Always on Top" or "Show on All Workspaces"
gnome-extensions prefs lyrics-anywhere-overlay@cxlyq.g.gmail.com
```

### 3.4 GitHub Release Automation (`.github/workflows/release.yml`)
Pushing a `v*` tag (e.g. `v0.1.0-linux.1` for a Linux-only pre-release, or `v0.1.0` for a full desktop release) triggers `.github/workflows/release.yml`:
1. Validates strict SemVer 2.0.0 syntax (`https://semver.org/`) and verifies that the exact tag version (without leading `v`, including any pre-release suffix such as `0.1.0-linux.1`) matches `desktop/package.json`, `desktop/src-tauri/tauri.conf.json`, and `desktop/src-tauri/Cargo.toml`.
2. Builds `.deb`, `.AppImage`, and `lyrics-anywhere-overlay@cxlyq.g.gmail.com.shell-extension.zip` on `ubuntu-24.04` (and Windows NSIS installer on `windows-latest` whenever the tag does not contain `-linux` or `include_windows` is enabled in `workflow_dispatch`).
3. Generates `SHA256SUMS.txt` and creates a **Draft GitHub Release** (`--draft`, plus `--prerelease` for hyphenated tags) for manual human review before publishing.
