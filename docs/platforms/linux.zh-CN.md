# LyricsAnywhere Linux 桌面端环境、适配与打包规范

> 语言：[English](linux.md) | **简体中文**
> **前置必读**：[跨端前后端桥接契约与播放时序规范](../client-bridge-contract.zh-CN.md) · [Windows 11 桌面端规范](windows.zh-CN.md) · [悬浮窗外部自定义 CSS 指南](../overlay-css-customization.zh-CN.md)
> **参考环境**：**Ubuntu 24.04 / 26.04 LTS（`x86_64`，GNOME Wayland 与 X11）**（与 Windows 11 共用同一套 Tauri v2 + Svelte 5 `desktop/` 工程）

本文档说明 **Linux 本地开发环境**、`desktop/src-tauri/src/platform/linux/` 中**已落地的系统适配层**、**可选独立 GNOME Shell 扩展**，以及 **`.deb` / `.AppImage` 打包与 GitHub Release 发布流程**。

---

## 1. Ubuntu 24.04 / 26.04 LTS（`x86_64`）本地开发环境

### 1.1 纯前端开发（Svelte 5 + Vite + Mock Bridge）
如果仅在浏览器中迭代 UI 组件（`desktop/src/`，自动启用 `mockBridge.ts` 模拟播放/暂停/切歌/AI 精讲），只需安装 **Node.js 22+ LTS** 与 **pnpm**：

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

### 1.2 完整桌面端编译与打包（Tauri v2 + Rust Core）
若需在 **Ubuntu 24.04 / 26.04 LTS（`x86_64`）** 上运行或打包完整 Tauri v2 桌面应用（`pnpm tauri dev` / `pnpm tauri build`），需安装 WebKit2GTK 4.1 系统库、打包工具与 Rust 工具链：

```bash
# 1. Tauri v2 与打包系统依赖（Ubuntu 24.04+ / 26.04 LTS 使用 WebKit2GTK 4.1）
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

# 2. 安装 Rust 工具链（使用 rustup，或激活本机 Conda `lyrics-anywhere` 环境）
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
source "$HOME/.cargo/env"
rustup component add rustfmt clippy

# 3. 验证 Rust Core 与桌面端构建（16 GiB 及以下内存设备建议限制 Cargo 并发如 -j 2）
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

cd desktop
pnpm check
pnpm build
pnpm tauri dev
```

> **Ubuntu 24.04 / 26.04 LTS 提示**：
> - **WebKit2GTK 4.1**：Ubuntu 24.04/26.04 已移除旧版 `libwebkit2gtk-4.0-dev`，Tauri v2 原生基于 `libwebkit2gtk-4.1-dev`（`libsoup3`）。
> - **NVIDIA + Wayland 透明渲染**：若在 Wayland + NVIDIA 环境下遇到 WebKitGTK 透明悬浮窗黑屏或闪烁，可尝试 `WEBKIT_DISABLE_DMABUF_RENDERER=1 lyrics-anywhere-desktop`。
> - **GLIBC 兼容性**：在 Ubuntu 26.04 LTS 本机构建的二进制依赖较新 `glibc`；对外分发的官方 `.deb` / `.AppImage` 由 GitHub Actions 在 `ubuntu-24.04` 环境中构建，兼顾 Ubuntu 24.04+ 及 Debian/Ubuntu 衍生版。

---

## 2. 通用底座与已实现的 Linux 专属适配层

Svelte 5 前端（`desktop/src/`）以及 Tauri 公共命令/同步/配置层（`desktop/src-tauri/src/{commands,state,sync_loop,config_store,custom_css}.rs`）与 Windows 11 **100% 复用**，所有 Linux 原生适配严格收敛于 `desktop/src-tauri/src/platform/linux/`（全链路 `#![forbid(unsafe_code)]` 纯安全 Rust）：

| 能力项 | 实现模块（`desktop/src-tauri/src/platform/linux/`） | 说明 |
| :--- | :--- | :--- |
| **三目录路径** | `storage.rs`（`$XDG_CACHE_HOME` / `$XDG_DATA_HOME`） | 严格分离缓存（`cache.db`）、用户数据（`userdata.db`、`config.json`、`custom-overlay.css`）与 Vibrato 词典（`assets/`）。 |
| **媒体状态监听** | `mpris.rs`（纯 Rust `zbus 5` D-Bus **MPRIS2**） | 多播放器优先级、`ignored_media_apps` 屏蔽、Spotify Snap `/com/spotify/ad/` 广告过滤、`i64`/`u64` `mpris:length` 兼容、漂移感知对账与切歌 `DirtyPositionGuard`。 |
| **安全凭据存储** | `credential_store.rs`（`keyring 3` `sync-secret-service` + `crypto-rust`） | 将大模型与翻译 API Key 写入 GNOME Keyring 或 KWallet（`org.freedesktop.secrets`），`config.json` 永不明文落盘密钥。 |
| **悬浮窗鼠标穿透** | `overlay.rs`（GTK3 `GtkWidget` + 子 WebView 递归持久化空 `cairo::Region`） | 针对拥有原生窗口的组件持久化设置空输入区域并在重显时复涂，确保 Wayland 与 X11 下锁定后鼠标点击稳定穿透。 |
| **全局穿透解锁快捷键** | `portal_shortcuts.rs`（纯 Rust `zbus` XDG Desktop Portal `GlobalShortcuts`） | 调用 `Registry.Register("org.lyricsanywhere.desktop")`，二次启动通过 `ListShortcuts` 静默复用授权，在 GNOME Wayland / KDE Plasma 6 / Hyprland 下响应 `Ctrl+Alt+L`；X11 会话自动回退至 Tauri X11 全局快捷键。 |
| **GNOME Wayland 悬浮置顶** | 配套 GNOME Shell 46–50 扩展（`desktop/linux-gnome-extension/lyrics-anywhere-overlay@cxlyq.g.gmail.com/`） | 与应用本体**完全独立打包**；自动为 `LyricsAnywhere Overlay` 应用 `make_above()` 置顶，并在扩展设置页提供实时生效的「始终置顶」与「跨所有工作区显示（`stick()`）」开关。 |
| **外部自定义悬浮窗 CSS** | 跨端公共模块 `custom_css.rs`（`$XDG_DATA_HOME/LyricsAnywhere/custom-overlay.css`） | 支持 2 秒自动热重载，详见 [悬浮窗外部自定义 CSS 指南](../overlay-css-customization.zh-CN.md)。 |

---

## 3. 打包与发布（`.deb`、`.AppImage` 与独立 GNOME 扩展）

### 3.1 本体与扩展严格分离原则
- 应用本体安装包（`.deb` 与 `.AppImage`）仅包含 LyricsAnywhere 主程序、图标与标准 XDG `.desktop` 入口，**不携带任何 GNOME Shell 扩展文件或大型词典**，确保非 GNOME 桌面环境零冗余。
- `.deb` 写入两个 `.desktop` 文件：
  - `/usr/share/applications/LyricsAnywhere.desktop`：应用启动器可见入口（含 `StartupWMClass=lyrics-anywhere-desktop`）。
  - `/usr/share/applications/org.lyricsanywhere.desktop.desktop`：隐藏入口（`NoDisplay=true`），用于匹配 XDG Desktop Portal `GlobalShortcuts` 的 `org.lyricsanywhere.desktop` 应用 ID，既不产生重复图标，也不会在 `~/.local/share/applications/` 留下卸载残留。
- 日语词典（IPADIC / UniDic）在应用内「资源与存储」按需下载，保持安装包极致精简。

### 3.2 Linux 本机打包与安装测试

```bash
# 在本机构建 .deb 安装包（14–16 GiB 内存机器建议限制 CARGO_BUILD_JOBS=2）
CARGO_BUILD_JOBS=2 pnpm --dir desktop tauri build --bundles deb

# 检查生成的 .deb 依赖元信息与文件列表
dpkg-deb -I desktop/src-tauri/target/release/bundle/deb/LyricsAnywhere_*_amd64.deb
dpkg-deb -c desktop/src-tauri/target/release/bundle/deb/LyricsAnywhere_*_amd64.deb

# 在 Ubuntu / Debian 本机安装并实测
sudo apt install ./desktop/src-tauri/target/release/bundle/deb/LyricsAnywhere_*_amd64.deb

# （可选）打包独立 GNOME Shell 扩展压缩包
./desktop/linux-gnome-extension/pack.sh /tmp/la-release
```

### 3.3 安装可选 GNOME Shell 扩展（GNOME Wayland 46–50）
在 GNOME Wayland 下，协议禁止客户端自行置顶于其他窗口之上。可从 GitHub Release 下载独立扩展包（或在源码目录运行 `./desktop/linux-gnome-extension/install.sh`）安装：

```bash
gnome-extensions install --force lyrics-anywhere-overlay@cxlyq.g.gmail.com.shell-extension.zip
gnome-extensions enable lyrics-anywhere-overlay@cxlyq.g.gmail.com

# 打开扩展偏好设置，随时切换「始终置顶」或「跨所有工作区显示」
gnome-extensions prefs lyrics-anywhere-overlay@cxlyq.g.gmail.com
```

### 3.4 GitHub Release 自动化发布流（`.github/workflows/release.yml`）
推送 `v*` 标签（如仅发布 Linux 预览版的 `v0.1.0-linux.1`，或全桌面正式版 `v0.1.0`）会自动触发 `.github/workflows/release.yml`：
1. 按 SemVer 2.0.0（`https://semver.org/`）严格校验标签语法，并要求去掉前缀 `v` 后的完整版本号（含预发布后缀如 `0.1.0-linux.1`）与 `desktop/package.json`、`desktop/src-tauri/tauri.conf.json`、`desktop/src-tauri/Cargo.toml` 完全一致。
2. 在 `ubuntu-24.04` 构建 `.deb`、`.AppImage` 与独立扩展包 `lyrics-anywhere-overlay@cxlyq.g.gmail.com.shell-extension.zip`（当标签不含 `-linux` 或手动在 `workflow_dispatch` 勾选 `include_windows` 时，同时在 `windows-latest` 构建 Windows NSIS 安装包）。
3. 自动生成 `SHA256SUMS.txt` 并创建 **Draft GitHub Release**（带 `-` 的标签自动标记为 Pre-release），待维护者在 GitHub 页面核验产物与说明后再手动点击发布。
