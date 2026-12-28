# LyricsAnywhere Linux Desktop Setup & Adaptation Spec (Ubuntu 26.04 LTS x86_64)

> Language: **English** | [简体中文](linux.zh-CN.md)
> **Prerequisite Reading**: [Cross-Platform Client Bridge Contract](../client-bridge-contract.md) · [Windows 11 Desktop Spec](windows.md)
> **Target Environment**: **Ubuntu 26.04 LTS (`x86_64`)** *(Tauri v2 + Svelte 5 shared `desktop/` codebase)*

This document covers the **Linux (Ubuntu 26.04 LTS x86_64) local development environment setup** for both frontend-only (browser mock) and full Tauri v2 desktop builds, as well as the planned OS adapter scope under `desktop/src-tauri/src/platform/linux/`.

---

## 1. Ubuntu 26.04 LTS (`x86_64`) Development Environment

### 1.1 Frontend-Only Development (Svelte 5 + Vite + Mock Bridge)
If you are only developing or iterating on UI components (`desktop/src/`) using `mockBridge.ts` in a browser (`pnpm dev`), you only need **Node.js 22+ LTS** and **pnpm**:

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

### 1.2 Full Desktop Build (Tauri v2 + Rust Core)
To compile and run the native Tauri v2 desktop application (`pnpm tauri dev` / `pnpm tauri build`) on **Ubuntu 26.04 LTS (`x86_64`)**, install the WebKit2GTK 4.1 system dependencies and Rust toolchain:

```bash
# 1. Tauri v2 system libraries (Ubuntu 24.04+ / 26.04 LTS uses WebKit2GTK 4.1, NOT 4.0)
sudo apt update
sudo apt install -y \
  build-essential \
  pkg-config \
  curl \
  wget \
  file \
  libssl-dev \
  libgtk-3-dev \
  libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  libxdo-dev \
  libdbus-1-dev \
  libsecret-1-dev

# 2. Rust toolchain (via rustup, or use the project's Conda `lyrics-anywhere` env)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
source "$HOME/.cargo/env"
rustup component add rustfmt clippy

# 3. Verify workspace + desktop checks
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

cd desktop
pnpm check
pnpm build
pnpm tauri dev
```

> **Notes for Ubuntu 26.04 LTS**:
> - **WebKit2GTK 4.1**: Ubuntu 24.04/26.04 dropped `libwebkit2gtk-4.0-dev`. Tauri v2 natively targets `libwebkit2gtk-4.1-dev` (`libsoup3`).
> - **`libdbus-1-dev` & `libsecret-1-dev`**: Required for upcoming Linux OS adapters (`platform/linux/` — MPRIS2 media session monitoring over D-Bus and Secret Service keyring storage).
> - **Wayland WebKitGPU Tip**: If you experience blank/black transparent overlay rendering on NVIDIA + Wayland under WebKitGTK, test with `WEBKIT_DISABLE_DMABUF_RENDERER=1 pnpm tauri dev`.
> - **GLIBC Portability**: Binaries compiled on Ubuntu 26.04 LTS target a newer `glibc`; for distributing `.deb`/`.AppImage` packages to older distros (e.g., Ubuntu 22.04/24.04), build release bundles in CI on Ubuntu 22.04/24.04 runners.

---

## 2. Shared Code vs. Linux-Specific Adapter Scope

The Svelte 5 frontend (`desktop/src/`) and Tauri command/sync layer (`desktop/src-tauri/src/{commands,state,sync_loop}.rs`) are **100% shared** with Windows 11. Only `desktop/src-tauri/src/platform/linux/` handles Linux specifics:

| Capability | Current Stub (`feat/desktop-tauri-svelte-init`) | Planned Full Linux Implementation |
| :--- | :--- | :--- |
| **Storage Paths** | Implemented (`$XDG_CACHE_HOME`, `$XDG_DATA_HOME`) | Production-ready |
| **Media Session** | Stub | D-Bus **MPRIS2** (`org.mpris.MediaPlayer2.Player`) listener via `zbus` |
| **Overlay Window** | Tauri `set_ignore_cursor_events` + `XDG_SESSION_TYPE` capability detection | Dual mode: X11 click-through + Wayland (`gtk-layer-shell` / `wlr-layer-shell`) + GNOME Wayland top-bar/fallback |
| **Secret Store** | In-memory | Linux **Secret Service** (`libsecret` / KWallet via `keyring`) |
