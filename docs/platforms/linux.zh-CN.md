# LyricsAnywhere Linux 桌面端环境与适配规范（Ubuntu 26.04 LTS x86_64）

> 语言：[English](linux.md) | **简体中文**
> **前置必读**：[跨端前后端桥接契约与播放时序规范](../client-bridge-contract.zh-CN.md) · [Windows 11 桌面端规范](windows.zh-CN.md)
> **目标环境**：**Ubuntu 26.04 LTS（`x86_64`）**（与 Windows 11 共用同一套 Tauri v2 + Svelte 5 `desktop/` 工程）

本文档整理在 **Ubuntu 26.04 LTS（x86_64）** 上开发与构建 `desktop/` 所需的全部前端与 Tauri 依赖环境，并明确 `desktop/src-tauri/src/platform/linux/` 的职责边界。

---

## 1. Ubuntu 26.04 LTS（`x86_64`）本地开发环境安装

### 1.1 纯前端开发（Svelte 5 + Vite + Mock Bridge）
如果仅在浏览器中并行开发 UI 组件（`desktop/src/`，自动启用 `mockBridge.ts` 模拟播放/暂停/切歌/AI 流式精讲），只需要安装 **Node.js 22+ LTS** 与 **pnpm**：

```bash
# 1. 安装 Node.js 22 LTS（推荐使用 nvm 管理版本）
curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.40.3/install.sh | bash
source ~/.bashrc
nvm install 22
nvm use 22

# 2. 通过 Corepack 启用 pnpm（或 npm install -g pnpm）
corepack enable
corepack prepare pnpm@latest --activate

# 3. 验证并启动独立前端开发服务器
node -v
pnpm -v
cd desktop
pnpm install
pnpm dev
# 浏览器访问：
#   http://localhost:1420/overlay.html  （悬浮歌词窗 + Mock 控制条）
#   http://localhost:1420/main.html     （设置页 / 词典管理 / AI 精讲面板）
```

### 1.2 完整桌面端编译与联调（Tauri v2 + Rust Core）
若需在 **Ubuntu 26.04 LTS（`x86_64`）** 上运行或打包完整 Tauri v2 桌面应用（`pnpm tauri dev` / `pnpm tauri build`），还需安装 WebKit2GTK 4.1 系统库与 Rust 工具链：

```bash
# 1. Tauri v2 系统依赖（Ubuntu 24.04+ / 26.04 LTS 使用 WebKit2GTK 4.1，不再使用旧版 4.0）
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

# 2. 安装 Rust 工具链（使用 rustup，或直接激活本机 Conda `lyrics-anywhere` 环境）
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
source "$HOME/.cargo/env"
rustup component add rustfmt clippy

# 3. 验证 Rust Core 与桌面端构建
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

cd desktop
pnpm check
pnpm build
pnpm tauri dev
```

> **Ubuntu 26.04 LTS 踩坑提示**：
> - **WebKit2GTK 4.1**：Ubuntu 24.04/26.04 已移除旧版 `libwebkit2gtk-4.0-dev`，Tauri v2 原生使用 `libwebkit2gtk-4.1-dev`（基于 `libsoup3`），切勿按 Tauri v1 旧教程安装 4.0 包。
> - **`libdbus-1-dev` 与 `libsecret-1-dev`**：为后续 `platform/linux/` 的 D-Bus MPRIS2 媒体监听与系统钥匙串（Secret Service）预装头文件，提前装好后续无需重配。
> - **NVIDIA + Wayland 透明渲染**：若在 Wayland + NVIDIA 环境下遇到 WebKitGTK 透明悬浮窗黑屏或闪烁，可尝试 `WEBKIT_DISABLE_DMABUF_RENDERER=1 pnpm tauri dev`。
> - **GLIBC 版本兼容性**：在 Ubuntu 26.04 LTS 本机构建的二进制依赖较新 `glibc`，对外发布通用 `.deb` / `.AppImage` 时建议由 GitHub Actions 的旧版 Ubuntu Runner 打包。

---

## 2. 通用底座与 Linux 专属适配边界

Svelte 5 前端（`desktop/src/`）以及 Tauri 公共命令与同步层（`desktop/src-tauri/src/{commands,state,sync_loop}.rs`）与 Windows 11 **100% 复用**，仅 `desktop/src-tauri/src/platform/linux/` 负责 Linux 系统适配：

| 能力项 | 当前通用底座状态（`feat/desktop-tauri-svelte-init`） | 后续 Linux 专项分支实现 |
| :--- | :--- | :--- |
| **三目录路径** | 已实现（`$XDG_CACHE_HOME` / `$XDG_DATA_HOME`） | 已可直接使用 |
| **媒体状态监听** | 占位接口 | 通过 `zbus` 监听 D-Bus **MPRIS2**（`org.mpris.MediaPlayer2.Player`） |
| **透明穿透悬浮窗** | 接入 Tauri `set_ignore_cursor_events` + `XDG_SESSION_TYPE` 能力探测 | X11 鼠标穿透 + Wayland（`wlr-layer-shell`）+ GNOME Wayland 降级/顶栏模式 |
| **安全凭据存储** | 内存态 | 接入 Linux **Secret Service**（`libsecret` / KWallet via `keyring`） |
