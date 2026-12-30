# 🎵 LyricsAnywhere

> 🌐 语言：[English](README.md) | **简体中文**

一款面向 **Windows 11**、**Linux** 与 **Android 16+**（规划中）的**跨平台桌面悬浮歌词与日语歌曲学习伴侣**。✨

在 Spotify 等平台听日文歌时，是否常常苦恼于没有桌面悬浮歌词、汉字没标假名/罗马音根本跟唱不了、译文残缺甚至冷门好歌搜不到歌词？**LyricsAnywhere** 会安静监听你设备上正在播放的音乐，在桌面上浮现轻盈可穿透的同步歌词，并把每一句打动你的歌词变成随点随学的日语词汇与语法课堂。🎧🗾

---

## ✨ 核心特性

- 🎶 **无感系统媒体同步**：原生监听操作系统媒体会话——Windows 11 **WinRT GSMTC**（四级多播放器优先级 + Spotify 广告过滤）与 Linux **D-Bus MPRIS2**（支持 Spotify Snap/Flatpak/原生版、Chrome/Firefox、VLC 等）；核心采用单调时钟插值（同步精度 `< 20 ms`）、切歌防抖与单曲持久化时间轴微调（`-0.2s` / `+0.2s`）。
- 🗾 **纯本地离线日语振假名与罗马音**：基于纯 Rust 形态素分词引擎 **Vibrato** 与按需下载的 **IPADIC / UniDic** 词典，精准切分汉字与送假名（`<ruby>`/`<rt>` 严格对齐），支持平文式（Hepburn）与训令式罗马音；内置空闲自动卸载机制，兼顾响应速度与低内存占用。
- 🌍 **整曲语境翻译 + 可选 LLM 当て字精校**：支持自带密钥（BYOK）接入主流大模型（**Gemini / ChatGPT / DeepSeek / Anthropic / Ollama / OpenRouter** 等）进行整曲连贯翻译（长曲自动分批防超限），也兼容 **Azure / Google / DeepL / 自定义 HTTP** 机翻；开启「LLM 当て字精校」后，还可在离线词典基线上自动修正歌词里的特殊艺术读音（当て字），且严格守恒不篡改原词。
- 🧠 **单句歌词 AI 语法与词汇精讲**：点击任意一句歌词，结合前后句语境实时输出直译/意译、重点词汇（原型、读音、词性、释义）、语法点（含 JLPT 分级）与文化背景解读，内置**一键测试模型连通性（Test LLM）**与思考动效。
- 🪟 **真·鼠标穿透悬浮窗 + 外部自定义 CSS**：无边框半透明悬浮歌词窗支持锁定后鼠标点击穿透、全局快捷键一键解锁（Wayland 接入 XDG Desktop Portal `GlobalShortcuts`，X11/Windows 原生全局热键，默认 `Ctrl+Alt+L`）、浅色/深色/跟随系统主题、简中/日/英三语切换与单实例防多开；支持编写外部 **`custom-overlay.css`**（2 秒热重载，可自由实现双行交错或日语竖排纵书 `writing-mode: vertical-rl` 等任意风格！）。
- 🔐 **全链路代理 + 隐私洁癖存储架构**：全网络模块统一支持直连 / 系统代理 / HTTP / HTTPS / SOCKS5 代理热切换；API Key 全部存入操作系统安全钥匙串（Windows **凭据管理器** / Linux **GNOME Keyring & KWallet**，绝不明文落盘）；双 SQLite 分离设计让临时缓存（`cache.db`）可一键清理而不伤及个人偏置与自定义歌词（`userdata.db`）。

---

## 📦 各平台进度

| 平台模块 | 当前状态 | 亮点特性 |
| :--- | :--- | :--- |
| 🦀 **Rust 共享核心 (`core/`)** | ✅ 已发布（`core-v0.2.0`） | 时间轴同步、多级+自定义 HTTP 歌词瀑布流、双库 v3 存储（手动导入与人工校正）、代理层、Vibrato 注音、翻译器、LLM 精讲、UniFFI 导出 |
| 🪟 **Windows 11 桌面端 (`desktop/`)** | ✅ **正式版（`v0.2.0`）** | 免 UAC NSIS 安装包（`*-setup.exe`，安装语言直通应用界面）、WinRT GSMTC 四级优先级、凭据管理器、穿透悬浮窗、单实例防多开 |
| 🐧 **Linux 桌面端 (`desktop/`)** | ✅ **正式版（`v0.2.0`）** | `.deb` + `.AppImage` + 可选独立 GNOME Shell 46–50 Wayland 置顶扩展 |
| 🤖 **Android 16+ 客户端 (`android/`)** | 🧭 规划中 | Kotlin + Jetpack Compose + `lyrics-ffi`（UniFFI） |

---

## 🗺️ 后续规划（Roadmap / TODO）

以下是我们接下来的功能演进方向（大致按由近及远的落地顺序排列，开发者详细任务拆分见 [docs/TODO.zh-CN.md](docs/TODO.zh-CN.md)）：

- [x] 📄 **用户自定义歌词导入界面**：直接在软件中导入本地 `.lrc` 或纯文本歌词（支持指定清晰的歌名与歌手、实时解析预览及已导入歌词管理），冷门曲目与自制歌词也能轻松离线匹配。
- [x] 🔌 **第三方歌词源接入与优先级排序**：自由添加多个自定义第三方歌词 API 并与 LRCLIB 统一排序检索优先级；提供开放的 [第三方歌词源协议规范](docs/lyrics-provider-spec.zh-CN.md) 与本地适配脚本模板，方便将非标准源本地转换后喂给软件。
- [x] ✏️ **右键歌词人工校正**：在「歌词与 AI 精讲」列表中右键任意一句歌词，即可手动修正原文、平假名振假名、罗马音或译文；校正结果独立保存在受保护的 `userdata.db` 中，后续播放自动优先命中。
- [ ] 🌐 **多语言学习与中日英互译增强（远期展望）**：面向更广泛的跨语种听歌场景，支持中文、日文、英文之间的灵活互译与智能源语言适配。
- [ ] 🤖 **Android 16+ 客户端开发（远期展望）**：基于 Kotlin + Jetpack Compose 与同一套 Rust 核心引擎，把轻量悬浮歌词与歌词学习体验带到手机端。

---

## 🚀 安装指南

前往 [GitHub Releases](https://github.com/Cxlyq/LyricsAnywhere/releases) 页面下载最新构建产物：

### 🪟 Windows 11（NSIS 安装包）

1. 下载 **`LyricsAnywhere_*_x64-setup.exe`** 并双击安装（采用当前用户 `currentUser` 免 UAC 权限安装；安装向导支持简体中文、日文与英文，所选语言会在首次启动时自动同步到应用界面与系统托盘）。
2. 从开始菜单或桌面快捷方式启动 **LyricsAnywhere**；若程序已最小化在系统托盘，再次双击快捷方式会自动唤起并聚焦已有主窗口。

### 🐧 Linux（`.deb` / `.AppImage` 与可选 GNOME 扩展）

- **Ubuntu / Debian 系（`.deb`）**：
  ```bash
  sudo apt install ./LyricsAnywhere_*_amd64.deb
  ```
- **通用 Linux 发行版（`.AppImage`）**：
  ```bash
  chmod +x LyricsAnywhere_*_amd64.AppImage
  ./LyricsAnywhere_*_amd64.AppImage
  ```
- **可选：GNOME Wayland 始终置顶扩展（GNOME Shell 46–50）**：
  Wayland 协议禁止普通窗口自行置顶于其他应用之上。为保证 KDE、Hyprland、X11 等非 GNOME 用户零冗余，GNOME 配套扩展与本体**完全独立打包**（`lyrics-anywhere-overlay@cxlyq.g.gmail.com.shell-extension.zip`）：
  ```bash
  gnome-extensions install --force lyrics-anywhere-overlay@cxlyq.g.gmail.com.shell-extension.zip
  gnome-extensions enable lyrics-anywhere-overlay@cxlyq.g.gmail.com

  # 可选：打开扩展设置，随时切换「始终置顶」或「跨所有工作区显示」
  gnome-extensions prefs lyrics-anywhere-overlay@cxlyq.g.gmail.com
  ```

### ⚡ 首次使用三步上手
1. 打开 **资源与存储（Assets & Storage）** 按需下载日语词典（轻量省内存推荐 **IPADIC**，高精注音可选 **UniDic**），安装包本体保持精简的同时即可离线显示振假名与罗马音。
2. *（可选）* 打开 **代理与 AI 服务（Proxy & AI Services）** 配置代理、填入你的大模型 API Key（可点击**测试连通性**一键验证）并启用翻译服务。
3. 打开 Spotify、Apple Music、网易云音乐、QQ 音乐或任意支持 GSMTC / MPRIS2 的播放器放一首歌——歌词、振假名、罗马音与译文就会自动浮现！按 **`Ctrl+Alt+L`**（或右键托盘菜单）即可随时切换悬浮窗鼠标穿透锁。🎉

---

## 🏗️ 架构总览

采用 **前后端分离 + Rust 共享核心** 的 Monorepo 架构：

- **`core/`**（已发布，标签 `core-v0.2.0`）：平台无关的 Rust 核心引擎
  - `core/lyrics-types`：公共跨端 DTO、配置、错误码与事件定义（兼容 Tauri IPC 与 Android UniFFI）
  - `core/lyrics-core`：完全解耦的业务子模块（`net` / `storage` / `lyrics` / `media_sync` / `assets` / `ja_annotator` / `translator` / `llm`）及 `LyricsEngine` 门面
  - `core/lyrics-ffi`：UniFFI 绑定层（供 Android Kotlin 调用）
  - `core/lyrics-cli`：无界面全链路联调与验收 CLI 工具
- **`desktop/`**（已发布 `v0.2.0`，Windows 11 与 Linux）：Tauri v2 + Svelte 5 + Vite + TypeScript 桌面端（`desktop/linux-gnome-extension/` 存放独立 GNOME Shell 扩展）
- **`android/`**（规划中）：Kotlin + Jetpack Compose 安卓端（Android 16+）

---

## 📚 协作文档与多 Agent 快速上手必读

任何新成员或新会话 Agent 在修改代码前，**必须依次阅读以下核心文档**：

1. **[docs/PRD-and-standards.zh-CN.md](docs/PRD-and-standards.zh-CN.md)** ([English](docs/PRD-and-standards.md))：完整软件需求、系统架构、跨平台策略、编码规范、双语文档规则与 Git 分支管理规则
2. **[docs/core-contract.zh-CN.md](docs/core-contract.zh-CN.md)** ([English](docs/core-contract.md))：Core 各解耦模块职责、FFI 兼容性铁律与 v1 输入输出契约
3. **[docs/client-bridge-contract.zh-CN.md](docs/client-bridge-contract.zh-CN.md)** ([English](docs/client-bridge-contract.md))：全端通用前后端桥接契约与播放/暂停/切歌时序规范（平台专属规范：[Windows 11](docs/platforms/windows.zh-CN.md) · [Linux](docs/platforms/linux.zh-CN.md)）
4. **[docs/desktop-ui-guidelines.zh-CN.md](docs/desktop-ui-guidelines.zh-CN.md)** ([English](docs/desktop-ui-guidelines.md))、**[docs/overlay-css-customization.zh-CN.md](docs/overlay-css-customization.zh-CN.md)** ([English](docs/overlay-css-customization.md)) 与 **[docs/lyrics-provider-spec.zh-CN.md](docs/lyrics-provider-spec.zh-CN.md)** ([English](docs/lyrics-provider-spec.md))：桌面端 UI 设计准则、外部 `custom-overlay.css` 定制与第三方自定义歌词源 HTTP 协议规范
5. **[docs/TODO.zh-CN.md](docs/TODO.zh-CN.md)** ([English](docs/TODO.md))：实时更新的里程碑进度、开发者详细待办清单与交接记录

---

## 🛠️ 从源码构建

### 1. 准备开发环境
- **Rust 工具链（`>= 1.85`）**及 `rustfmt` / `clippy`（以下两种方式任选其一）：
  - **方式 A — 官方 `rustup`（推荐）**：
    ```bash
    # Linux / macOS（Windows 请前往 https://rustup.rs/ 下载 rustup-init.exe）
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
    source "$HOME/.cargo/env"
    rustup component add rustfmt clippy
    ```
  - **方式 B — 使用 Conda（`conda-forge`）创建独立环境**：
    ```bash
    conda create -n lyrics-anywhere -c conda-forge rust -y
    conda activate lyrics-anywhere
    ```
- **Node.js 22+ LTS 与 pnpm 12+**（可通过 `corepack enable && corepack prepare pnpm@latest --activate` 启用）
- **平台系统依赖**：Windows 请参考 [docs/platforms/windows.zh-CN.md](docs/platforms/windows.zh-CN.md)（MSVC Build Tools + WebView2），Linux 请参考 [docs/platforms/linux.zh-CN.md](docs/platforms/linux.zh-CN.md)（`libwebkit2gtk-4.1-dev`、`libgtk-3-dev`、`libayatana-appindicator3-dev`、`libdbus-1-dev`、`libsecret-1-dev` 等）。

### 2. 检查并运行

```bash
# 1. 验证 Rust Core 格式化、静态检查与全量测试
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 2. 检查并启动桌面端
cd desktop
pnpm install
pnpm check
pnpm tauri dev
```

---

## 🙏 第三方库与致谢

LyricsAnywhere 的诞生离不开以下优秀的开源项目与社区公益服务，在此致以诚挚感谢：

- **[Vibrato](https://github.com/daac-tools/vibrato)**（DAAC Tools）与 **[ruzstd](https://github.com/KillingSpark/zstd-rs)**：高速纯 Rust 实现的 MeCab 兼容日语形态素分析引擎，搭配开源的 **IPADIC** 与 **UniDic** 词典，让本项目无需任何 C++ 编译链即可离线完成精准日语注音与罗马音转换。
- **[LRCLIB](https://lrclib.net/)**：开放、无门槛的社区同步歌词库，为本项目提供开箱即用的默认同步歌词源。
- **[Tauri v2](https://v2.tauri.app/)** 与 **[Svelte 5](https://svelte.dev/)**：轻量级跨平台桌面外壳与极致简洁的细粒度响应式前端框架。
- **[zbus](https://github.com/dbus2/zbus)** 与 **[keyring-rs](https://github.com/hwchen/keyring-rs)**：纯 Rust D-Bus 通信（驱动 Linux MPRIS2 媒体监听与 XDG Desktop Portal 全局快捷键）以及跨平台系统安全凭据库集成。
- **[Tokio](https://tokio.rs/)**、**[reqwest](https://github.com/seanmonstar/reqwest)**、**[rusqlite](https://github.com/rusqlite/rusqlite)**、**[serde](https://serde.rs/)**、**[sysinfo](https://github.com/GuillaumeGomez/sysinfo)** 与 **[UniFFI](https://mozilla.github.io/uniffi-rs/)**：坚实可靠的异步运行时、TLS/代理网络栈、嵌入式 SQLite 双库存储、内存预算探测与面向 Android 的 FFI 桥接基础设施。

---

## 📄 开源协议

本项目基于 **GNU General Public License v3.0（`GPL-3.0-only`）** 开源，面向所有人免费使用；任何基于本项目二次开发并分发的衍生作品亦须按同等协议开源其源代码。完整协议文本见 [LICENSE](LICENSE)。
