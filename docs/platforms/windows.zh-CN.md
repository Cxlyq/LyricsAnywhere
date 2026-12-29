# LyricsAnywhere Windows 11 桌面端实现规范（Tauri v2 + Svelte 5）

> 语言：[English](windows.md) | **简体中文**
> **前置必读**：[跨端前后端桥接契约与播放时序规范](../client-bridge-contract.zh-CN.md) · [Core 接口契约](../core-contract.zh-CN.md)
> **目标平台**：**Windows 11**（统一 `desktop/` 工程结构，后续通过 `platform/linux/` 平滑扩展 Linux 桌面端）

本文档定义 Windows 11 桌面端的 **工程目录结构、Svelte 5 Runes 编码红线、Tauri v2 IPC 命令/事件清单，以及 Windows 11 原生适配细节**（GSMTC、Win32 透明穿透悬浮窗、Windows 凭据管理器）。

---

## 1. 技术选型与 Svelte 5 编码红线

- **桌面端外壳**：**Tauri v2**（`desktop/src-tauri`，通过 Cargo 相对路径直接依赖 `../../core/lyrics-core` 与 `../../core/lyrics-types`）
- **WebView 前端**：**Svelte 5** + **Vite** + **TypeScript** + **Tailwind CSS**
  - 核心选型理由：**极致轻量级定位**（无 Virtual DOM，常驻 20Hz 悬浮歌词窗的内存与 CPU 开销最低）。

### 1.1 Svelte 5 强制编码规范（人类开发者与多 Agent 均须遵守）

1. **严格只使用 Svelte 5 Runes 语法**：
   - 统一使用 `$state`、`$derived`、`$effect`、`$props`、`$bindable` 及 `.svelte.ts` 响应式状态模块。
   - **严禁混写 Svelte 4 旧语法**（禁止 `export let`、`$:` 响应式标签、`createEventDispatcher`、`on:click` 指令；统一改用 `onclick={...}` 与回调函数 Prop）。
2. **源码全英文铁律**：
   - `desktop/src/` 与 `desktop/src-tauri/` 内所有注释、TSDoc/JSDoc、日志及报错文本必须全英文（遵循 [PRD-and-standards.zh-CN.md §3](../PRD-and-standards.zh-CN.md)）；面向用户的界面文案通过 i18n 资源文件支持多语言。
3. **20Hz 悬浮窗渲染隔离**：
   - 严禁在每次 50ms `syncTick` 到来时触发整份歌词列表重渲染；行内进度 `lineProgress` 必须隔离到细粒度响应式绑定（如 CSS 变量 `--line-progress` 或独立进度条组件）。
4. **`desktop/src/` 零平台硬编码**：
   - 前端代码中严禁写 `if (isWindows)` 类判断，所有平台差异化 UI 均依据 `DesktopBootstrapState.capabilities` 能力标记渲染。

---

## 2. `desktop/` 目录结构规划

Windows 11 与未来 Linux 桌面端共享同一套 `desktop/` 工程，操作系统差异严格收口在 `desktop/src-tauri/src/platform/` 之下：

```text
desktop/
├── package.json
├── tsconfig.json
├── svelte.config.js
├── vite.config.ts                     # 多入口构建：overlay.html + main.html
├── overlay.html                       # 无边框透明置顶悬浮歌词窗入口
├── main.html                          # 设置 / 词典管理 / 手动搜词 / AI 精讲主窗口入口
├── src/                               # 平台无关的 Svelte 5 前端（Win11 / Linux 复用）
│   ├── types/
│   │   ├── core.ts                    # 严格字节级镜像 core/lyrics-types v1 契约
│   │   └── desktop.ts                 # DesktopBootstrapState / DesktopUiSettings / DesktopEvent
│   ├── bridge/
│   │   ├── client.ts                  # DesktopBridge 统一抽象接口（命令 + 事件订阅）
│   │   ├── tauriBridge.ts             # 生产环境 Tauri v2 invoke / listen 实现
│   │   └── mockBridge.ts              # 浏览器独立开发 Mock（模拟播放/暂停/切歌/流式精讲）
│   ├── state/                         # Svelte 5 `.svelte.ts` Runes 状态模块
│   │   ├── playback.svelte.ts         # 当前曲目、syncSnapshot、歌词/注音/译文 + 防脏数据守卫
│   │   ├── explainer.svelte.ts        # 单句 AI 精讲流式状态
│   │   ├── settings.svelte.ts         # 外观、代理、LLM Profile、翻译器、资源包状态
│   │   └── overlay.svelte.ts          # 悬浮窗可见性、穿透锁定与平台能力标记
│   ├── components/
│   │   ├── RubyLine.svelte            # HTML <ruby> 汉字振假名 + 罗马音 + 译文渲染组件
│   │   └── OffsetControls.svelte      # 单曲偏移微调控件
│   └── windows/
│       ├── overlay/                   # 悬浮歌词窗根视图与排版
│       └── main/                      # 设置分页、词典管理、手动搜词弹窗与 AI 精讲面板
└── src-tauri/                         # 独立 Cargo 包（保持根 Workspace `core/` CI 无头轻量）
    ├── Cargo.toml                     # 路径依赖 ../../core/lyrics-core 与 ../../core/lyrics-types
    ├── tauri.conf.json                # 桌面端通用窗口与权限配置
    ├── tauri.windows.conf.json        # Windows 专属覆盖配置（NSIS/MSI、托盘图标等）
    └── src/
        ├── main.rs                    # Windows 子系统入口（Release 隐藏控制台窗口）
        ├── lib.rs                     # Tauri 构建、系统托盘、全局快捷键与插件注册
        ├── state.rs                   # AppState：Arc<LyricsEngine> + 水合快照缓存 + UI 配置
        ├── commands.rs                # 全部 #[tauri::command] 命令实现（Win11 / Linux 共享）
        ├── sync_loop.rs               # 20Hz Sync Ticker + CoreEventListener 转发与管线触发
        └── platform/                  # ★ 操作系统差异隔离层
            ├── mod.rs                 # 抽象 Trait：MediaSessionMonitor / OverlayController / SecretStore
            ├── windows/               # [本阶段实现] Windows 11 原生适配
            │   ├── mod.rs
            │   ├── gsmtc.rs           # WinRT GSMTC 监听 + 切歌脏进度过滤器
            │   ├── overlay.rs         # Win32 WS_EX_TRANSPARENT / HWND_TOPMOST 穿透置顶
            │   ├── credential_store.rs# Windows 凭据管理器（API Key 安全保管）
            │   └── paths.rs           # %LOCALAPPDATA% / %APPDATA% 三目录解析
            └── linux/                 # [仅留占位 stub] 未来实现 MPRIS2 + Wayland/X11 + Secret Service
                └── mod.rs
```

> **Cargo Workspace 边界说明**：`desktop/src-tauri` 刻意**不加入**根目录 `Cargo.toml` 的 `members`，避免无头 Linux CI 运行 `cargo test --workspace` 时引入桌面 GUI 系统依赖（WebView2 / GTK / WebKitGTK）；桌面端自有独立检查流程，通过相对路径直接编译复用 `core/lyrics-core`。

---

## 3. 桌面端 IPC 契约（Tauri Commands 与 Events）

### 3.1 Tauri 推送事件通道

| 通道名 | 载荷类型 | 方向 | 说明 |
| :--- | :--- | :--- | :--- |
| `core-event` | `CoreEvent`（见 [client-bridge-contract.zh-CN.md](../client-bridge-contract.zh-CN.md)） | 后端 → 全部窗口 | 由 `LyricsEngine` 的 `CoreEventListener` 直接转发 |
| `desktop-event` | `DesktopEvent`（见下） | 后端 → 全部窗口 | 悬浮窗锁定/显示状态变化与跨窗口 UI 设置同步 |

```ts
export type DesktopEvent =
  | { event: "overlayStateChanged"; payload: OverlayWindowState }
  | { event: "uiSettingsChanged"; payload: DesktopUiSettings };

export interface OverlayWindowState {
  visible: boolean;
  locked: boolean;       // true => 已开启 Win32 WS_EX_TRANSPARENT 鼠标穿透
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
  furiganaScale: number;          // 如 0.48
  activeTextColor: string;
  inactiveTextColor: string;
  strokeColor: string;
  strokeWidthPx: number;
  backgroundOpacity: number;      // 0.0..=1.0
  autoHideWhenPaused: boolean;
  unlockHotkey: string;           // 默认 "Ctrl+Alt+L"
  closeBehavior: "hideToTray" | "quit";
  uiLocale: "system" | "zh-CN" | "ja" | "en";
  themeMode: "system" | "light" | "dark";
  ignoredMediaApps: string[];     // 用户希望忽略的媒体源进程列表
}

export interface LlmProfileView {
  id: string;
  displayName: string;
  kind: LlmKind;
  baseUrl: string;
  model: string;
  temperature: number;
  maxTokens?: number;
  hasApiKey: boolean;             // 密钥保存在 Windows 凭据管理器，不直接明文回显
  apiKeyMasked?: string;          // 如 "sk-****8f2a"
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

### 3.2 Tauri 上行命令（`invoke`）

所有可失败命令统一返回 `Result<T, CoreError>`，确保前端只需一套错误处理逻辑。

| 分组 | Command 名称 | 入参 | 返回值 | 说明 |
| :--- | :--- | :--- | :--- | :--- |
| **启动水合** | `get_bootstrap_state` | 无 | `DesktopBootstrapState` | 每个窗口（`overlay` / `main`）挂载时必调 |
| **同步与偏移** | `adjust_offset` | `{ deltaMs: number }` | `number` | 持久化写入 `userdata.db` 并即时推送 `syncTick` |
| | `set_offset` | `{ offsetMs: number }` | `number` | 直接设置或归零偏移 |
| **歌词操作** | `refetch_lyrics` | `{ forceRefresh: boolean }` | `LyricDocument` | 对当前曲目重跑搜词瀑布流并重跑注音/翻译 |
| | `search_lyrics_manual` | `{ query: ManualSearchQuery }` | `LyricsSearchCandidate[]` | 手动关键词候选搜词 |
| | `select_lyrics_candidate` | `{ track, providerId, candidateId }` | `LyricDocument` | 绑定选中歌词并触发 `tick_sync()` + 注音/翻译 |
| | `import_manual_lyrics` | `{ track, rawLrc: string }` | `LyricDocument` | 写入受保护 `userdata.db` 并触发 `tick_sync()` + 注音 |
| **AI 精讲/精校** | `explain_line` | `{ request: ExplainLineRequest }` | `LineExplanation` | 边通过 `explainStreamChunk` 推流边返回最终结构化卡片 |
| | `cancel_explain` | `{ requestId: string }` | `void` | 取消正在进行的流式精讲 |
| | `refine_japanese_annotations` | `{ lyricDocId: string }` | `AnnotationResult` | 供传统机翻/无翻译用户手动触发独立 LLM 当て字精校 |
| **资源与存储** | `list_assets` | 无 | `AssetDescriptor[]` | 查询词典清单与安装/内存加载状态 |
| | `download_asset` / `cancel_asset_download` | `{ assetId: string }` | `void` / `boolean` | 走全局代理的断点续传下载与取消 |
| | `import_local_asset` | `{ assetId, srcPath: string }` | `void` | 本地离线导入词典（含 SHA-256 校验） |
| | `load_asset` / `unload_asset` / `uninstall_asset` | `{ assetId: string }` | `void` | 热加载、内存卸载、先卸载后删文件的安全卸载 |
| | `get_storage_stats` / `clear_cache` | 无 / `{ scope: CacheScope }` | `StorageStats` / `void` | 三目录占用统计与按域清空缓存 |
| **配置与凭据** | `get_core_settings_view` | 无 | 脱敏配置视图 | 返回代理、注音配置、目标语言与脱敏后的 LLM/翻译器视图 |
| | `update_network_config` / `test_connectivity` | `{ netConfig }` / `{ targetUrl }` | `void` / `number` | 热更新全局代理 / 探测连通延迟（ms） |
| | `update_annotator_config` | `{ annotatorConfig }` | `void` | 更新罗马音风格与 `enableLlmRefinement`，若当前有歌词则即时重推注音 |
| | `save_llm_profiles` / `save_active_translator` | Profile / Translator 表单 | `void` | 密钥写入 Windows 凭据管理器，并在内存中热注入 Core |
| **窗口控制** | `update_ui_settings` | `{ settings: DesktopUiSettings }` | `void` | 持久化至 `data_dir/ui-settings.json` 并广播 `uiSettingsChanged` |
| | `set_overlay_locked` / `set_overlay_visible` | `{ locked }` / `{ visible }` | `void` | 应用 Win32 穿透锁定/显示控制并广播 `overlayStateChanged` |
| | `open_main_window` | `{ tab?: string }` | `void` | 唤起或聚焦主窗口（如点击歌词行精讲或从托盘打开设置） |
| | `quit_app` | 无 | `void` | 优雅取消在途任务、释放常驻词典内存并彻底退出全部窗口与系统托盘 |

---

## 4. Windows 11 原生适配规范（`platform/windows/`）

### 4.1 WinRT GSMTC 媒体监听（`gsmtc.rs`）
- 使用官方 `windows` crate 调用 `GlobalSystemMediaTransportControlsSessionManager`。
- 订阅 `CurrentSessionChanged` 与 `SessionsChanged`，并对当前活跃会话订阅 `MediaPropertiesChanged`、`TimelinePropertiesChanged`、`PlaybackInfoChanged`。
- **四级多播放器优先级与广告过滤**（对齐 Linux `mpris.rs`）：
  1. 正在播放的专属音乐软件（Spotify、Apple Music、网易云音乐、QQ 音乐、酷狗、酷我、YesPlayMusic、YouTube Music Desktop、foobar2000、MusicBee、AIMP、Tidal、Qobuz、Amazon Music、Windows Media Player、VLC、mpv 等）
  2. 正在播放的其它媒体软件（如 Edge、Chrome、Firefox 等浏览器标签页）
  3. 未播放（暂停/停止）的专属音乐软件（暂停 > 停止）
  4. 其它未播放会话
  - 自动过滤 Spotify 广告条目，避免触发无效搜词。
- **切歌脏进度清洗（关键防抖配合）**：
  - Windows GSMTC 在切歌瞬间经常先触发 `MediaPropertiesChanged`，再隔几十毫秒才触发 `TimelinePropertiesChanged`，导致短暂出现**“新歌标题 + 上一首歌末尾的 `position` + 旧 `LastUpdatedTime`”**。
  - 过滤规则：检测到 `(title, artist)` 变化但 `LastUpdatedTime` 仍等于上一首歌的时间戳（或时长变化且进度仍停留在旧歌末尾）时，先将初始 `position_ms` 归零（配当前墙上时间 `captured_at_ms`），待新的 `TimelinePropertiesChanged` 到达后再刷新精确锚点；叠加 Core 侧 250ms 防抖可彻底杜绝进度条闪跳。

### 4.2 Win32 无边框透明穿透悬浮窗（`overlay.rs`）
- 窗口属性：无边框（`decorations: false`）、透明背景（`transparent: true`）、不在任务栏显示（`skipTaskbar: true`）、置顶（`alwaysOnTop: true`）。
- **锁定（鼠标穿透）模式**：
  - 通过 Tauri `window.set_ignore_cursor_events(true)`（底层切换 Win32 `WS_EX_TRANSPARENT`）并结合 `WS_EX_NOACTIVATE`，确保锁定后点击或悬停完全穿透，不抢占全屏游戏或办公软件焦点。
- **可靠解锁机制**：
  1. 系统托盘右键菜单（**解锁悬浮窗** / **打开设置** / **退出**）；
  2. 全局快捷键（默认 `Ctrl+Alt+L`，通过 `tauri-plugin-global-shortcut` 支持自定义）。

### 4.3 Windows 凭据管理器（`credential_store.rs`）
- LLM API Key、传统翻译 API Key 与自定义代理密码均写入 Windows Credential Manager（命名空间 `LyricsAnywhere`）。
- 非敏感元数据保存在 `data_dir/settings.json`，启动时组装后仅在内存中注入 `LyricsEngine`，绝不明文落盘或明文回传前端。

### 4.4 Windows 三目录路径映射（`paths.rs`）
- `cache_dir`：`%LOCALAPPDATA%\LyricsAnywhere\cache`
- `data_dir`：`%APPDATA%\LyricsAnywhere\data`（同时存放可选热重载样式 `custom-overlay.css`）
- `assets_dir`：`%LOCALAPPDATA%\LyricsAnywhere\assets`

### 4.5 系统托盘语言、单实例防多开与 NSIS 打包
- **托盘系统语言自动识别**：当 `uiLocale` 为 `"system"` 时，通过零 `unsafe` 的 WinRT `GlobalizationPreferences::Languages()` 自动读取 Windows 显示语言，确保中文/日文系统下托盘右键菜单与主界面语言一致。
- **单实例防多开**：通过 `tauri-plugin-single-instance`（首位插件）拦截重复启动，程序最小化在托盘时再次双击快捷方式会自动唤起并聚焦已有主窗口。
- **Windows NSIS 安装包配置（`tauri.windows.conf.json`）**：
  - 默认 `currentUser` 免 UAC 安装模式、附带 GPL-3.0-only 许可协议页、`downloadBootstrapper` WebView2 兜底引导，支持英文 / 简体中文 / 日文安装向导语言选择。
  - 通过安装后 NSIS 钩子（`packaging/windows/installer-hooks.nsh`）将向导中选择的语言（`en` / `zh-CN` / `ja`）写入 `%APPDATA%\LyricsAnywhere\data\installer-locale.txt`，主程序在下次启动时一次性消费并持久化到 `ui-settings.json`，确保安装选定语言与首次打开的主界面和托盘菜单严格一致。
  - 本机打包命令：
    ```powershell
    pnpm --dir desktop tauri build --bundles nsis
    ```
  - 输出产物：`desktop/src-tauri/target/release/bundle/nsis/LyricsAnywhere_<version>_x64-setup.exe`。

---

## 5. Windows 11 本机开发前置环境

在 Windows 11 上构建并运行 `desktop/` 需要以下四项环境：

1. **Node.js 22+ 与 pnpm**（可通过 `corepack enable` 启用）
2. **Rust Stable 工具链（`x86_64-pc-windows-msvc`）** 及 `rustfmt`、`clippy` 组件
3. **Microsoft C++ Build Tools（Visual Studio 2022 Build Tools）**：需勾选 **"使用 C++ 的桌面开发"**（含 MSVC v143 与 Windows 10/11 SDK）
4. **Microsoft Edge WebView2 Runtime**（Windows 11 默认内置）
