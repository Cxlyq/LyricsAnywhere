# LyricsAnywhere 开发进度与待办看板（TODO）

> 语言：[English](TODO.md) | **简体中文**
> **最后更新**：2026-12-30
> **当前阶段**：`第二阶段半：v0.2.0 后桌面端与核心功能演进`（第一阶段 Rust Core M0–M6 已打标签 `core-v0.1.0`；第二阶段 Windows 11 与 Linux 双端桌面版已发布 `v0.2.0`）
> **当前分支**：`main`
> **Rust 环境**：`conda activate lyrics-anywhere`（`rustc 1.100.1` / `cargo 1.100.1` / `clippy 0.1.100` / `rustfmt 1.11.0`）

---

## 快速交接指南（多 Agent / 新会话必看）

1. 先读 [docs/PRD-and-standards.zh-CN.md](PRD-and-standards.zh-CN.md) 与 [docs/core-contract.zh-CN.md](core-contract.zh-CN.md)。
2. **强制语言规范**：
   - 所有源代码文件的注释、文档注释、日志与报错文本**必须全部使用英文**。
   - 任何 Markdown 文档变更都必须在同一次 Commit 中**同步更新英文版（`*.md`）与简体中文版（`*.zh-CN.md`）**。
3. 每次开始新子任务前，从 `main` 切出功能分支（如 `feat/core-net-proxy`），将开发分支推送至 GitHub（`git push -u origin <branch>`），通过检查后以 `--no-ff` 合并回 `main`，并**保留远端开发分支以便溯源**。
4. 提交前必须通过：
   ```bash
   conda activate lyrics-anywhere
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```
5. 完成任务后**务必同步更新 `docs/TODO.md` 与本文件的复选框及底部「进度交接日志」**。

---

## 第一阶段：Rust Core 核心引擎（M0 – M6）

### M0：仓库骨架、环境搭建与 v1 契约冻结（已完成）
- [x] 明确核心模块解耦、跨端 I/O 标准、双库三目录存储架构与大型资源生命周期管理方案
- [x] 本机创建 Conda Rust 环境（`lyrics-anywhere`）并验证 `rustc` / `cargo` / `clippy` / `rustfmt`
- [x] 编写同步维护的中英文核心工程文档（`README`、`docs/PRD-and-standards`、`docs/core-contract`、`docs/TODO`）
- [x] 初始化 Cargo Workspace（`core/lyrics-types`、`core/lyrics-core`、`core/lyrics-ffi`、`core/lyrics-cli`）
- [x] 实现 `lyrics-types` v1 完整 DTO、错误码、事件定义与序列化兼容性单元测试
- [x] 搭建 `lyrics-core` / `lyrics-ffi` / `lyrics-cli` 编译骨架与 CI 配置，全量通过 `fmt` / `clippy` / `test`
- [x] 规范 Git 主分支为 `main`，完成 M0 提交并推送至 GitHub 远端 `origin`
- [x] 引入官方 GNU GPLv3（`GPL-3.0-only`）开源协议 `LICENSE` 并确立远端开发分支留存溯源规则

### M1：统一网络代理层（`net`）与双库存储层（`storage`）（已完成）
- [x] 分支 `feat/core-net-proxy`：实现 `NetClient`（`Direct` / `System` / `HTTP` / `HTTPS` / `SOCKS5` 代理、超时重试、热更新与连通性测试）
- [x] 分支 `feat/core-storage-dual-db`：实现 `CacheStore` (`cache.db`) 与 `UserDataStore` (`userdata.db`) 及 SQLite Schema Migration
- [x] 实现 `StorageStats` 统计与 `clear_cache(CacheScope)`
- [x] 专项测试：模拟 Android 清除缓存（物理删除 `cache.db`），验证自动重建与 `userdata.db` 零影响

### M2：多级歌词检索与 LRC 解析（`lyrics`）（已完成）
- [x] 分支 `feat/core-lyrics-lrclib`：实现曲目元数据清洗器（剥离 Remastered / feat / 全半角归一化）与 `TrackFingerprint`
- [x] 实现 LRC 解析器（标准 LRC、多时间戳、逐字增强 LRC、双语合并、纯文本降级）
- [x] 实现 `LrclibProvider`（精确匹配 + 模糊搜索降级）及 L0→L1→L2 瀑布流调度
- [x] 支持用户手动导入 `.lrc` 与手动关键词候选搜词

### M3：媒体状态接收与时间轴同步引擎（`media_sync`）（已完成）
- [x] 分支 `feat/core-media-sync`：实现切歌防抖、单调时钟播放进度插值、倍速/暂停/Seek 校准
- [x] 实现当前高亮行二分查找与行内进度计算
- [x] 联动 `UserDataStore` 实现单曲 `offset_ms` 持久化与快捷键微调
- [x] 编写 Mock Clock 确定性同步精度单测（误差 `< 20ms`）

### M4：大型资源包管理（`assets`）与日语注音引擎（`ja_annotator`）（已完成）
- [x] 分支 `feat/core-assets-manager`：实现资源清单、`net` 代理断点下载（进度事件 + 取消令牌）、SHA-256 校验、原子落盘、本地导入
- [x] 实现 `unload → delete` 安全卸载流（释放内存与 Windows 文件锁）
- [x] 分支 `feat/core-ja-annotator`：接入 `vibrato` + UniDic 压缩词典，实现热加载/热卸载与无词典无损降级
- [x] 实现汉字/送假名精准切分算法（Ruby 对齐）与 Hepburn 平文式罗马音转换
- [x] 实现 LLM 当て字注音覆盖合并接口与单元测试

### M5：第三方翻译与 LLM 单句精讲（`translator` & `llm`）（已完成）
- [x] 分支 `feat/core-llm-provider`：实现 `OpenAiCompatibleProvider`（ChatGPT / DeepSeek / Ollama 等）与 `GeminiNativeProvider`，支持 SSE 流式输出
- [x] 实现 `LyricExplainer`（带前后文上下文 Prompt、流式吐字事件、结构化解析与缓存）
- [x] 分支 `feat/core-translator`：实现 `LlmBatchTranslator`（整曲上下文 JSON 翻译 + 行数校验 + 可选当て字精校）
- [x] 实现传统机翻适配器（Azure / Google / DeepL / Custom HTTP）及 WireMock 集成测试

### M6：`LyricsEngine` 门面整合、CLI 验收与 UniFFI 导出（已完成）
- [x] 分支 `feat/core-facade-ffi`：完成 `LyricsEngine` 全流程编排与快速切歌 `CancellationToken` 防竞态机制
- [x] 暴露 `on_memory_pressure()` 内存压力释放接口（联动卸载大型词典）
- [x] 完善 `lyrics-cli` 全链路联调工具（模拟媒体状态 → 搜词 → 注音 → 翻译 → 精讲 → 切代理 → 清缓存）
- [x] 在 `lyrics-ffi` 中完成 UniFFI 绑定导出并验证生成无报错的 Kotlin 接口代码
- [x] 打标签 `core-v0.1.0`

---

## 第二阶段：桌面端 Tauri v2 + Svelte 5（已完成 — 已发布 `v0.2.0`）
- [x] 冻结全端通用前后端桥接契约与播放/暂停/切歌时序模型（`docs/client-bridge-contract.zh-CN.md`）及 Windows 11 桌面端 Tauri v2 + Svelte 5 实现规范（`docs/platforms/windows.zh-CN.md`）
- [x] 初始化 `desktop/` Tauri v2 + Svelte 5 + Vite + TypeScript 工程并直连 `core/lyrics-core`（内置 `mockBridge.ts` 支持前后端并行开发），并整理 Ubuntu 26.04 LTS（`x86_64`）环境文档（`docs/platforms/linux.zh-CN.md`）
- [x] Windows 11：WinRT GSMTC 媒体监听（四级多播放器优先级与广告过滤）+ 透明置顶鼠标穿透悬浮窗 + 多语言系统托盘与全局快捷键 + 凭据管理器 + 单实例防多开 + NSIS 打包（`tauri.windows.conf.json`，`v0.2.0`）
- [x] Linux（L0/L1）：Ubuntu 26.04 LTS 开发环境与基线启动验收 + D-Bus MPRIS2 媒体监听（纯 Rust `zbus`、多播放器优先级、Spotify Snap 广告/类型兼容与切歌脏进度保护，`feat/desktop-linux-mpris`）
- [x] Linux（L2）：Linux Secret Service 凭据安全存储（`platform/linux/credential_store.rs`，基于 `keyring` `sync-secret-service` + `crypto-rust`，`feat/desktop-linux-secrets`）
- [x] Linux（L3-A）：悬浮窗鼠标穿透修复（GTK3 `GtkWidget` + 子 WebView 持久化空 `cairo::Region` 并在重新显示时复涂）+ XDG Desktop Portal `GlobalShortcuts`（`Registry.Register` + `ListShortcuts`/`BindShortcuts`/`Activated`，`feat/desktop-linux-overlay`）
- [x] Linux（L3-B）：配套极简 GNOME Shell 46–50 扩展（`desktop/linux-gnome-extension/`，自动 `make_above()` 置顶 + 可选跨工作区常驻开关 `prefs.js` / GSettings + CI 校验，`feat/desktop-linux-gnome-extension`）
- [x] Linux（L4）：Ubuntu 端到端实机联调、`.deb` / `.AppImage` 打包配置（`tauri.linux.conf.json`）、独立 GNOME 扩展打包脚本（`pack.sh`）与 GitHub Draft Release 工作流（`.github/workflows/release.yml`，`feat/desktop-linux-packaging`）
- [x] 前端设置页（代理、API Key 钥匙串存储、资源包下载/加载/卸载管理、存储统计与一键清缓存）
- [x] 单句歌词 AI 精讲侧边卡片 UI
- [x] 桌面端 UI 视觉重构（方案 A Fluent 2 × Linear/Apple 极简设计准则与语义 Token、固定视口独立滚动分栏、浮动 Toast 与悬浮窗毛玻璃胶囊、优雅退出与中/日/英多语言）
- [x] 跨平台悬浮窗外部自定义 CSS（`data_dir/custom-overlay.css` 加载与 2 秒热重载监听、`@layer la-overlay-defaults` 级联层 + `--la-*` CSS 变量 + 稳定 `.la-*` 选择器与双语指南 `docs/overlay-css-customization(.zh-CN).md`，`feat/desktop-custom-overlay-css`）

## 第二阶段半：v0.2.0 后功能演进规划（按实现难度与开发周期由易到难排序）

> **排序依据**：结合当前 `lyrics-core` 与 `desktop/` 已有代码底座的复用程度、数据库/契约改动范围以及跨端复杂度综合排序。

### P1 · 用户自定义歌词导入界面（已随 `desktop v0.3.0` / `core-v0.2.0` 发布）
*已在 `feat/desktop-manual-lyrics-import-ui` 完成。*
- [x] **Core 与桌面端 IPC（`core/lyrics-core` 与 `desktop/src-tauri/src/commands.rs`）**：
  - [x] 将 `userdata.db` 幂等升级至 schema v2（为 `manual_lyrics` 增加 `title`/`artist` 元数据列），并在 `UserDataStore` → `LyricsService` → `LyricsEngine` → Tauri 命令与 `tauriBridge.ts` / `mockBridge.ts` 补齐 `preview_manual_lyrics`、`list_manual_lyrics`、`delete_manual_lyrics`
  - [x] 删除手动歌词时自动清理 `preferred_provider = "manual"` 并在命中当前曲目时立即重拉自动歌词；提前导入其它歌曲时仅落盘不抢占当前正在播放的歌词
  - [x] 新增 `preview_lyrics` 导入前预解析校验（行数、同步/纯文本状态、示例时间戳与 `[ti:...]`/`[ar:...]` 标签提取）并补充单元测试
- [x] **桌面端前端交互（`ManualLyricsImportModal.svelte`、`MainApp.svelte` 与 `i18n/`）**：
  - [x] 基于原生 `<dialog>` 实现无障碍**导入自定义歌词**弹窗（支持 `.lrc`/`.txt` 选择、拖放导入与直接粘贴）
  - [x] 自动填充当前播放歌曲或 LRC 内嵌 `[ti]`/`[ar]` 标签的歌名与歌手，同时支持离线手动指定任意曲目
  - [x] 实时防抖解析预览（同步徽章、总行数、格式化示例时间戳），为手动歌词曲目展示 **手动导入** 徽章与一键**恢复自动**按钮
  - [x] 在「词典与存储」页新增**已导入的自定义歌词**管理列表，并补齐中/日/英三语词条与零警告校验

### P2 · 第三方自定义歌词源接入、优先级排序与数据适配标准（已随 `desktop v0.3.0` / `core-v0.2.0` 发布）
*已在 `feat/core-desktop-custom-lyrics-providers` 完成。*
- [x] **第三方歌词供应协议标准文档（`docs/lyrics-provider-spec(.zh-CN).md`）**：
  - [x] 冻结开放的 **LyricsAnywhere 自定义歌词 HTTP 协议 v1**（`/v1/match`、`/v1/search`、`/v1/lyrics/{candidateId}`、鉴权头、状态码语义与严格 JSON 校验规范）
  - [x] 提供零第三方依赖的 Python 3 本地适配器参考脚本模板，方便用户将非标上游接口本地转换后喂给软件
- [x] **配置契约与密钥隔离（`core/lyrics-types` 与 `desktop/src-tauri/src/config_store.rs`）**：
  - [x] 在 `CoreConfig.lyrics_providers` 中向前兼容新增 `LyricsProviderKind`、`LyricsProviderConfig`、`LyricsProviderTestResult`（`#[serde(default = "default_lyrics_providers")]`）
  - [x] 自定义歌词源 `apiKey` 从 `core-settings.json` 剥离并统一存入操作系统安全钥匙串（`lyrics-provider:{id}`），补充防明文落盘与回填单测
- [x] **Core 适配器实现（`core/lyrics-core/src/lyrics/`）**：
  - [x] 实现经由 `NetClient` 的 `CustomHttpLyricProvider`（继承全局代理、重试、取消与鉴权头，严格校验 JSON 格式）并支持配置内置 `LrclibProvider` 优先级
  - [x] 新增 `LyricsEngine::update_lyrics_providers(...)`（运行时原子热更新瀑布流顺序）与 `LyricsEngine::test_lyrics_provider(...)`（连通性与协议合规探活）
  - [x] 补充单元测试验证多源优先级回退（`404` 顺延）、禁用源跳过、搜词与选词及非法 JSON 报错
- [x] **桌面端配置 UI（`MainApp.svelte` → `代理与 AI 服务`）**：
  - [x] 新增**歌词供应源与优先级**卡片：支持增删改查自定义 HTTP 歌词源、启停开关、上移/下移优先级排序与一键**测试**探测（中/日/英三语）

### P3 · 右键歌词人工校正与 `userdata.db` 持久化覆盖（已随 `desktop v0.3.0` / `core-v0.2.0` 发布）
*已在 `feat/core-desktop-user-lyric-corrections` 完成。*
- [x] **受保护存储库升级（`core/lyrics-core/src/storage/userdata_store.rs`）**：
  - [x] 将 `USERDATA_SCHEMA_VERSION` 从 `2` 幂等迁移至 `3`（`migrate_v3`），新增受保护表 `user_annotation_overrides` 与 `user_translation_overrides`（严格物理隔离于 `cache.db`，清理缓存永不丢失），并实现 `copy_overrides_to_doc` 跨原文派生保留未改动行的校正记录
- [x] **Core 覆盖合并与编辑接口（`core/lyrics-types` 与 `core/lyrics-core`）**：
  - [x] 新增 `UserAnnotationOverride`、`UserTranslationOverride`、`LineCorrectionRequest` DTO，在 `ja_annotator` 补齐 `merge_user_overrides` / `build_user_edited_line`，并在 `LyricsEngine` 暴露 `apply_line_correction`、`reset_line_overrides`、`list_user_override_lines`、`refresh_translation_view`
  - [x] **编辑原文**：将当前 `LyricDocument` 派生写入 `manual_lyrics`（L0a），保留原始时间轴、迁移其余行的用户校正与缓存译文，并通过 `CoreEvent::LyricsLoaded` 即刻生效
  - [x] **编辑振假名 / 罗马音**：严格校验分段与原文字符守恒、自动片假名转平假名、自动重算罗马音（支持自定义罗马音覆盖），并在 `annotate_lyrics` 与 `apply_llm_ruby_overrides` 每次加载时叠加最高优先级 `UserEdited` 层（即便未加载离线词典亦可人工标注）
  - [x] **编辑译文**：每次加载自动将 `user_translation_overrides` 叠加至 `TranslationResult`（即便未开启自动翻译器也能显示用户手工补写的译文）
  - [x] 补充确定性 Core 单元测试，验证 `UserEdited > LlmRefined > Offline` 优先级、清空 `cache.db` 后保留校正、改原文派生保留其余行覆盖以及 `reset_line_overrides` 恢复默认
- [x] **桌面端右键菜单与编辑面板（`LineCorrectionModal.svelte`、`MainApp.svelte` 与 `i18n/`）**：
  - [x] 在「歌词与 AI 精讲」每行歌词上接入防溢出右键菜单（`oncontextmenu`）及键盘可达的行内 `⋯` 操作按钮（**编辑与校正该行**、**编辑歌词原文**、**编辑假名注音与罗马音**、**编辑歌词翻译**、**恢复该行默认结果**）
  - [x] 基于原生 `<dialog>` 打造 `LineCorrectionModal.svelte`（实时 `<ruby>` 预览、逐汉字分词假名输入、可选自定义罗马音、译文编辑与**恢复默认**按钮），并在主界面展示轻量 **已校正** 徽章（实时同步主窗与悬浮窗，支持中/日/英三语）

### P4 · 多语言学习与中日英互译增强（远期展望 · 难度：★★★★☆ · 预计 4–7 天）
*已有底座：桌面端界面已支持简中/日/英三语，`CoreConfig.target_lang` 已支持任意目标翻译与精讲语言。*
- [ ] **智能语种识别与语言对路由（`core/lyrics-core`）**：
  - [ ] 升级 `detect_language_hint`，精准区分日文（`ja`）、中文（简/繁 `zh`）、英文（`en`）及多语混排歌词
  - [ ] 新增按源语言配置的翻译路由规则（如 `ja → zh-CN`、`en → zh-CN`、`zh → en`），源语言与目标语言一致时自动跳过冗余翻译
- [ ] **多语种注音引擎插件化（`core/lyrics-core`）**：
  - [ ] 将日语注音抽象为通用 `LanguageAnnotator` Trait，便于未来按需扩展中文拼音/粤拼标注或英文音标/短语高亮，并统一复用 `AnnotationResult` 管线与资源包生命周期管理
- [ ] **分语种 AI 单句精讲 Prompt 模板（`core/lyrics-core/src/llm/explainer.rs`）**：
  - [ ] 根据 `(source_lang, target_lang)` 覆盖全部 6 组中日英互译方向定制精讲模板（日语输出 JLPT 语法/词性、英语输出 CEFR/习语搭配、中文输出 HSK/成语/语境解析）
  - [ ] 补充中↔日、日↔英、中↔英方向路由与结构化 JSON 解析回归测试
- [ ] **桌面端交互**：
  - [ ] 在设置页提供快捷目标语言与分源语言路由规则配置，支持按曲目语种独立控制注音/罗马音显示

---

## 第三阶段：Android 16+ 客户端 — Kotlin Compose（远期展望 · 难度：★★★★★ · 预计 2–4 周）
*已有底座：`core/lyrics-ffi` 已导出并验证可生成无报错的 Kotlin 绑定 `lyrics_ffi.kt`，`docs/client-bridge-contract.zh-CN.md` 已冻结 Android 三目录与内存压力回调规范。*
- [ ] **工程骨架与原生交叉编译链**：
  - [ ] 初始化 `android/` Gradle + Kotlin + Jetpack Compose 工程（适配 Android 16+ `targetSdk`）
  - [ ] 搭建 `cargo-ndk` 构建脚本与 GitHub Actions CI，自动化产出 `arm64-v8a` / `x86_64` `liblyrics_ffi.so` 与 `lyrics_ffi.kt`
- [ ] **系统媒体监听与 Android 16 合规**：
  - [ ] 实现 `NotificationListenerService` + `MediaSessionManager` 实时媒体播放监听（对齐桌面端多播放器优先级与广告过滤）
  - [ ] 实现权限引导流（通知使用权、`SYSTEM_ALERT_WINDOW` 悬浮窗权限、电池优化白名单）与 Android 16+ 合规前台服务及通知栏快捷锁/解锁操作
- [ ] **存储路径、内存托管与原生悬浮窗**：
  - [ ] 将 `Context.cacheDir` / `Context.filesDir` / `Context.noBackupFilesDir/assets` 注入 `StoragePaths`，并对接 `ComponentCallbacks2.onTrimMemory` → `LyricsEngine::on_memory_pressure()`
  - [ ] 通过 Android Keystore / EncryptedSharedPreferences 安全托管 API Key
  - [ ] 实现基于原生 `WindowManager` 的轻量悬浮歌词窗（点击穿透锁、通知栏一键解锁、横竖屏与挖孔安全区适配、外观自定义）
- [ ] **移动端界面与打包发布**：
  - [ ] 使用 Jetpack Compose 实现主界面（实时歌词、AI 单句精讲底部抽屉、代理与 AI 配置、资源包管理、自定义歌词导入与行级校正）
  - [ ] 在 `.github/workflows/release.yml` 中接入签名 APK / AAB 构建发布任务

---

## 进度交接日志

| 日期 | 阶段 | 摘要 | 备注 |
| :--- | :--- | :--- | :--- |
| 2026-12-28 | M0 | 完成架构定型、Conda `lyrics-anywhere` Rust 1.100.1 环境搭建、中英文双语 `docs/` 文档体系、Cargo Workspace、`lyrics-types` v1 契约代码、CI 工作流并推送至 GitHub `main`；`fmt`/`clippy`/`test` 全绿。 | 下一步：从 `main` 切出 `feat/core-net-proxy` 启动 M1（统一网络与代理层 + 双库 SQLite 存储层）。 |
| 2026-12-28 | M0 | 引入官方 GNU GPLv3（`GPL-3.0-only`）`LICENSE`，更新 `Cargo.toml` 与双语文档，并将 Git 规范升级为“开发分支推送至 GitHub 且 `--no-ff` 合并后保留溯源”（`chore/repo-license-and-git-policy`）。 | 下一步：从 `main` 切出 `feat/core-net-proxy` 启动 M1。 |
| 2026-12-28 | M1 | 在 `feat/core-net-proxy` 完成 `net::NetClient`（`rustls-tls` + Direct/System/HTTP/HTTPS/SOCKS5 代理、原子热更新、退避重试、`CancellationToken`、连通性探测）并接入 `LyricsEngine`，12 项测试全绿。 | 下一步：从 `main` 切出 `feat/core-storage-dual-db` 实现双库 SQLite 存储层。 |
| 2026-12-28 | M1 | 在 `feat/core-storage-dual-db` 完成 `storage::StorageManager`（`cache.db` 外部清空自愈 + `userdata.db` 受保护持久化 + `StorageStats` + 按范围 `clear_cache`）并接入 `LyricsEngine`，全部 15 项测试通过并合入 `main`。 | 下一步：从 `main` 切出 `feat/core-lyrics-lrclib` 启动 M2（曲目清洗、LRC 解析、LRCLIB 瀑布流检索）。 |
| 2026-12-28 | M2 | 在 `feat/core-lyrics-lrclib` 完成 `lyrics` 模块（曲目清洗与 SHA-256 指纹、标准/多时间戳/逐字增强/双语/纯文本 LRC 解析器、`LrclibProvider` 精确+模糊打分检索、L0→L1→L2 瀑布流与手动导入/选词）并接入 `LyricsEngine`，全部 24 项测试通过并合入 `main`。 | 下一步：从 `main` 切出 `feat/core-media-sync` 启动 M3（切歌防抖、单调时钟插值、二分定位与单曲偏移持久化）。 |
| 2026-12-28 | M3 | 在 `feat/core-media-sync` 完成 `media_sync` 模块（`Clock`/`SystemClock`/`MockClock`、切歌防抖、旧时间戳保护、倍速/暂停/Seek 插值、二分定位与间奏检测、`UserDataStore` 单曲偏移持久化）并接入 `LyricsEngine`，全部 29 项测试通过并合入 `main`。 | 下一步：从 `main` 切出 `feat/core-assets-manager` 启动 M4（大型资源包生命周期管理 + 日语注音引擎）。 |
| 2026-12-28 | M4 | 在 `feat/core-assets-manager` 完成 `assets::AssetManager`（资源清单、经由 `net` 代理的 HTTP 206 断点续传、进度/状态事件、SHA-256 校验、原子落盘、离线导入与 `unload → delete` 安全卸载）并接入 `LyricsEngine`，全部 31 项测试通过。 | 下一步：从 `main` 切出 `feat/core-ja-annotator` 实现 Vibrato 日语注音、Ruby 对齐、罗马音与 LLM 当て字融合。 |
| 2026-12-28 | M4 | 在 `feat/core-ja-annotator` 完成 `ja_annotator`（纯 Rust `vibrato` + `ruzstd`、热加载/卸载与 `on_memory_pressure`、汉字/送假名精准 Ruby 对齐、Hepburn/Kunrei 罗马音及助词 `は/へ/を`、三层优先级守恒融合、分层缓存与 `enable_llm_refinement` 唯一总开关），全部 36 项测试通过并合入 `main`。 | 下一步：从 `main` 切出 `feat/core-llm-provider` 启动 M5（大模型协议适配、流式单句精讲与批量翻译）。 |
| 2026-12-28 | M5 | 在 `feat/core-llm-provider` 完成纯协议层 `llm::LlmProvider`（OpenAI 兼容 / Gemini 原生 / Anthropic + 增量 SSE 流式拆包）与按需单句精讲 `LyricExplainer`（前后文上下文、流式事件、缓存与 Markdown 降级）并接入 `LyricsEngine`，全部 40 项测试通过。 | 下一步：从 `main` 切出 `feat/core-translator` 实现整曲批量翻译、独立当て字精校与传统机翻适配器。 |
| 2026-12-28 | M5 | 在 `feat/core-translator` 完成 `translator` 模块（`LlmBatchTranslator` 整曲翻译 + 联动 `enable_llm_refinement` 自动触发 M4 当て字融合、独立轻量当て字精校、Azure / Google / DeepL / CustomHttp 批量适配器与 `cache.db` 缓存）并接入 `LyricsEngine`，全部 42 项测试通过并合入 `main`。 | 下一步：从 `main` 切出 `feat/core-facade-ffi` 启动 M6（切歌防竞态编排、CLI 全链路验收、UniFFI Kotlin 导出与 `core-v0.1.0` 标签）。 |
| 2026-12-28 | M6 | 在 `feat/core-facade-ffi` 完成第一阶段 Rust Core 收官：快速切歌 `CancellationToken` 编排管线、`lyrics-cli`（`demo`/`info`/`fetch`）全链路验收、`lyrics-ffi` 完整 UniFFI 导出并实测生成 Android Kotlin 绑定 `lyrics_ffi.kt`；43 项测试全绿，合入 `main` 并打标签 **`core-v0.1.0`**。 | 下一步：可启动第二阶段 `desktop/`（Tauri v2 桌面端）或第三阶段 `android/`（Kotlin Compose 安卓端）。 |
| 2026-12-28 | M2 | 修复 `lrc_parser` 逐字增强 LRC 解析中未闭合/字面量 `<`（如 `<3`、`<music>`）贪婪吞噬后续 `<mm:ss.xx>` 时间戳及拆分同时间戳片段的缺陷（`fix/core-lrc-inline-angle-bracket`），补充对应回归单测，全部 25 项测试通过并合入 `main`。 | 下一步：从 `main` 切出 `feat/core-media-sync` 启动 M3。 |
| 2026-12-28 | M4 | 修复 `AssetManager::import_local_asset` 在 SHA-256 校验或落盘失败时状态卡死在 `AssetState::Verifying` 且未清理 `.tmp` 临时文件的缺陷（`fix/core-assets-import-fail-state`），补充状态恢复回归单测，全部 37 项测试通过并合入 `main`。 | 下一步：从 `main` 切出 `feat/core-llm-provider` 启动 M5。 |
| 2026-12-28 | 第二阶段（设计） | 冻结全端通用前后端桥接契约与播放/暂停/切歌时序规范（`docs/client-bridge-contract(.zh-CN).md`）、Windows 11 Tauri v2 + Svelte 5 实现规范与 `desktop/` 目录规划（`docs/platforms/windows(.zh-CN).md`），确定 Svelte 5 Runes 作为桌面端轻量前端框架（`docs/client-bridge-and-windows`）。 | 下一步：补齐本机 Windows 11 开发工具链（Rust/MSVC/pnpm）并初始化 `desktop/` Tauri v2 + Svelte 5 工程。 |
| 2026-12-29 | 第二阶段（仓库） | 新增 `.gitattributes` 统一跨平台源码为 LF 换行（`chore/repo-gitattributes-lf`），并在 Windows 11 本机验证 `cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets -- -D warnings` 全绿通过。 | 下一步：初始化 `desktop/` Tauri v2 + Svelte 5 + Vite + TypeScript 工程。 |
| 2026-12-29 | 第二阶段（桌面底座） | 在 `feat/desktop-tauri-svelte-init` 完成跨 Windows/Linux 通用的 `desktop/` 底座：Svelte 5 Runes + Vite 6 + Tailwind v4 前端（`types/core.ts`、`tauriBridge.ts`、可交互 `mockBridge.ts`、带双键防脏数据守卫的 Runes 状态库、`overlay.html` + `main.html` 双窗）、Tauri v2 公共 Rust 外壳（`AppState`、`sync_loop`、24 项公共命令及 `platform/` Win/Linux 隔离层），并补齐 Ubuntu 26.04 LTS（`x86_64`）环境搭建文档（`docs/platforms/linux(.zh-CN).md`）。实测 `svelte-check` 0 错 0 警告、`vite build`、`cargo fmt`、`cargo clippy -D warnings` 及 Windows MSVC 二进制编译全绿。 | 下一步：可并行推进前端样式细化（`pnpm --dir desktop dev`）与 Windows 11 原生适配分支（`feat/desktop-win11-gsmtc-overlay`：GSMTC + 托盘/快捷键 + 凭据库）。 |
| 2026-12-29 | 第二阶段（CI） | 新增 `.github/workflows/desktop-ci.yml`（`ci/desktop-ci-workflow`），对所有 `desktop/` 改动强制执行零警告 `svelte-check --threshold warning`、`vite build`，并在 `ubuntu-latest` + `windows-latest` 双平台矩阵运行 Tauri Rust `fmt` / `clippy -D warnings` / `test`。 | 下一步：开展 Windows 11 原生适配（`feat/desktop-win11-gsmtc-overlay`）或并行前端 UI 迭代。 |
| 2026-12-29 | 第二阶段（Win11） | 在 `feat/desktop-win11-gsmtc-overlay` 完成 Windows 11 端到端原生适配：WinRT GSMTC 实时媒体监听（含切歌脏进度过滤与进程名归一化 `platform/windows/gsmtc.rs`）、Windows 凭据管理器安全持久化（`platform/windows/credential_store.rs` + `config_store.rs`）、系统托盘菜单与全局穿透解锁快捷键 `Ctrl+Alt+L`（`tray.rs`），并在 `MainApp.svelte` 补齐手动搜词、LLM Profile 与翻译器配置表单。实测 `svelte-check` 0 错 0 警告、`vite build`、`cargo fmt`、`cargo clippy -D warnings`、5 项单测及完整 Windows 可执行文件构建全绿。 | 下一步：在 Windows 11 运行 `pnpm --dir desktop tauri dev` 实测播放联调，并优化悬浮窗与主窗视觉体验，或开启 Linux MPRIS2 适配。 |
| 2026-12-29 | 第二阶段（CI 修复） | 将 `platform/windows/secrets.rs` 重命名为 `credential_store.rs`（`fix/desktop-win11-credential-store-file`），解决根目录 `.gitignore` 中 `secrets.*` 误忽略该源码文件导致 GitHub Actions `Desktop CI` 失败的问题。 | 确认 GitHub Actions `Desktop CI`（Ubuntu + Windows）全部转绿。 |
| 2026-12-29 | 第二阶段（代理修复） | 在根目录 `Cargo.toml` 为 `reqwest` 补齐 `system-proxy`（`windows-registry`）、`http2` 与 `charset` 特性使 Windows 系统代理真正生效；优化 `MainApp.svelte` 代理测试流程：点测速前自动应用当前表单、展示 `CoreError.detail` 详因，并明确区分 `HTTP` / `SOCKS5` 与 `HTTPS（TLS 代理服务器）`（`fix/core-desktop-proxy-system-and-ux`）。 | 继续在 Windows 11 实机联调播放与显示优化。 |
| 2026-12-29 | 第二阶段（注音修复） | 在 `AssetManager` 新增纯 Rust `.tar.xz` 解包（`lzma-rust2` + `tar`）并在 `JapaneseAnnotator::load_from_file` 补充对历史已下载 `.tar.xz` 的自动原地自愈解包，解决 Vibrato 词典无法加载导致无振假名且 `Load into RAM` 静默失败的问题；同时将 Tauri `load_asset` 改为 `spawn_blocking` 异步执行、修复前端错误吞没与 `StorageStats` 未实时刷新，并用 `lyrics-cli annotate` 实测真实 IPADIC 词典振假名与罗马音输出（`fix/core-desktop-vibrato-tar-xz-extract`）。 | 讨论词典内存与加载策略，随后推进悬浮窗视觉优化。 |
| 2026-12-29 | 第二阶段（词典托管） | 实现全自动词典生命周期策略（`feat/core-desktop-auto-dict-lifecycle`）：`AnnotatorConfig` 向前兼容新增 `preferred_dictionary_id` 与 `idle_unload_secs`（默认 300 秒）；Core 侧实现缓存优先按需懒加载、基于 OS 可用内存（`sysinfo` + `AvailableRamProvider`）的轻词典回退/低内存降级与 `unload_if_idle()` 闲置自动卸载；桌面端接入 10 秒闲置巡检与面向普通用户的资源页交互（下载/设为默认/空闲自动释放）；补充覆盖 `lyrics-types`、`lyrics-core` 与 `desktop/src-tauri` 的确定性单测并纳入双端 CI。 | 推进悬浮窗视觉打磨及 Linux MPRIS2 适配。 |
| 2026-12-29 | 第二阶段（优雅退出） | 在 `feat/desktop-graceful-quit` 新增 `quit_app` 命令、主界面侧边栏退出按钮与关闭按钮行为配置（最小化到托盘 / 直接退出），退出前自动取消在途任务并释放常驻词典内存。 | 切出 `feat/desktop-i18n-multilang` 实现中/日/英多语言支持。 |
| 2026-12-29 | 第二阶段（多语言 UI） | 在 `feat/desktop-i18n-multilang` 完成简体中文（`zh-CN`）、日文（`ja`）、英文（`en`）全动态界面多语言支持：零依赖强类型 Svelte 5 Runes i18n 模块（`desktop/src/i18n/`）、默认跟随系统的 `uiLocale` 设置（与歌词翻译语言 `CoreConfig.targetLang` 解耦）、自动同步 `<html lang>`、本地化全部 `CoreError.code` 与内置词典简介，以及系统托盘菜单实时切换重建（`tray::update_tray_language`）。 | 切出 `feat/desktop-ui-redesign` 落地桌面端 UI 设计准则（方案 A）并全面重构主窗口与悬浮窗视觉。 |
| 2026-12-29 | 第二阶段（UI 重构） | 在 `feat/desktop-ui-redesign` 落盘双语桌面端 UI 设计准则（`docs/desktop-ui-guidelines(.zh-CN).md`）并全面重构主窗口与悬浮窗：基于 `color-scheme` + `light-dark()` 的 `tokens.css` 语义色彩与浅/深/跟随系统 `themeMode` 切换、固定 `100dvh` 视口独立滚动 App Shell（歌词自动居中跟随 + 窄窗图标栏 + `@container` 容器查询自适应）、右下角浮动 `ToastHost`（`popover="manual"`）以及悬停浮现毛玻璃控制胶囊的纯净悬浮歌词舞台。 | 可在 Windows 11 运行 `pnpm --dir desktop tauri dev` 体验新界面，随后推进 Linux MPRIS2 适配或第三阶段 Android 客户端。 |
| 2026-12-29 | 第二阶段（同步歌词修复） | 修复 `LrclibProvider::fetch_best` 在 `/api/get` 精确命中纯文本记录时提前短路、跳过 `/api/search` 同步歌词打分优选的缺陷，补充双场景回归单测，并在主窗口显示「同步歌词 / 纯文本」状态徽章、悬浮窗新增纯文本无时间轴明确提示（`fix/core-desktop-prefer-synced-lyrics`）。 | 继续 Windows 11 实机听歌验证，随后推进 Linux MPRIS2 适配或第三阶段 Android 客户端。 |
| 2026-12-29 | 第二阶段（Linux L0/L1） | 完成 Ubuntu 26.04.1 LTS（GNOME Wayland）开发环境验收与基线启动实测（顶栏托盘与透明渲染正常，记录 Wayland 鼠标穿透问题待 L3 修复）；在 `feat/desktop-linux-mpris` 实现纯 Rust `zbus` D-Bus MPRIS2 媒体监听（`platform/linux/mpris.rs`），支持多播放器优先级、`ignored_media_apps` 过滤、Spotify 广告过滤、`u64`/`i64` `mpris:length` 兼容、漂移感知对账与切歌 `DirtyPositionGuard`，13 项桌面 Rust 单测及 `fmt`/`clippy -D warnings` 全绿通过。 | 实机验证 Spotify Snap 歌词联动，随后切出 `feat/desktop-linux-secrets` 进入 L2（Linux Secret Service 密钥库）。 |
| 2026-12-29 | 第二阶段（Linux L2） | 在 `feat/desktop-linux-secrets` 实现 Linux Secret Service（`org.freedesktop.secrets`）凭据安全存储（`platform/linux/credential_store.rs`，基于 `keyring` `sync-secret-service` + `crypto-rust`，原生支持 GNOME Keyring 与 KWallet 并优雅处理锁库/无守护进程报错），补全无头 CI 确定性单测及跨平台 `config_store` 防明文落盘与回填单测（18 项单测全绿 + 本机 GNOME Keyring 真机闭环测试）。 | 切出 `feat/desktop-linux-overlay` 进入 L3（GTK3/Wayland 鼠标穿透修复、XDG Desktop Portal `GlobalShortcuts`、GNOME Wayland 方案 A 完善与方案 B 配套扩展）。 |
| 2026-12-29 | 第二阶段（Linux L3-A） | 在 `feat/desktop-linux-overlay` 完成 Linux 方案 A 悬浮窗与 Wayland 全局快捷键：通过 `GtkWidget` 与子 WebView 递归持久化空 `cairo::Region` 修复 Wayland/GTK3 鼠标穿透（`platform/linux/overlay.rs`，重显时自动复涂）；以纯 Rust `zbus` 接入 XDG Desktop Portal `GlobalShortcuts`（`platform/linux/portal_shortcuts.rs`，支持 `Registry.Register`、`ListShortcuts` 免重复弹窗复用、`BindShortcuts`/`Activated` 与 XKB 触发器转换）；完成 `tray.rs` 与 `platform/mod.rs` 按会话分流，23 项 CI 单测全绿。 | 在 Ubuntu 26.04 GNOME Wayland 实机验证鼠标穿透与 `Ctrl+Alt+L` 全局快捷键，确认后合入 `main` 并推进 L3-B（配套 GNOME Shell 扩展）与 L4 打包。 |
| 2026-12-29 | 第二阶段（Linux L3-B） | 在 `feat/desktop-linux-gnome-extension` 新增配套极简 GNOME Shell 46–50 扩展（`desktop/linux-gnome-extension/lyrics-anywhere-overlay@cxlyq.g.gmail.com/`），为 GNOME Wayland 悬浮窗自动提供 `make_above()` 始终置顶与实时生效的「始终置顶 / 跨所有工作区显示」偏好设置开关（`prefs.js` + GSettings Schema + `install.sh` 一键安装/卸载脚本）；调整 `vite.config.ts` 插件顺序为 `[svelte(), tailwindcss()]` 规避开发态冷启动 CSS 竞态；并在 `.github/workflows/desktop-ci.yml` 补齐扩展语法/Schema/元数据 CI 校验。 | 在 Ubuntu 26.04（GNOME 50.1）实机安装并验证自动置顶与跨工作区开关，合入 `main` 后推进外部自定义 CSS（`feat/desktop-custom-overlay-css`）与 L4 打包。 |
| 2026-12-29 | 第二阶段（自定义 CSS） | 在 `feat/desktop-custom-overlay-css` 实现跨 Windows/Linux 通用的悬浮窗外部 CSS 定制能力：安全读取 `data_dir/custom-overlay.css`（512 KiB 上限、启动直注 + 2 秒变更热重载 `CustomOverlayCssChanged` 事件）、将内置样式迁入 `@layer la-overlay-defaults` 并改用 `--la-*` CSS 变量与稳定 `.la-*`/`data-la-*` 选择器（无需 `!important`、界面零冗余）、补齐跨平台 Rust 单测，并新增中英文指南 `docs/overlay-css-customization(.zh-CN).md`（含双行交错与日语竖排纵书 `vertical-rl` 范例）。 | 进入 Phase L4（`feat/desktop-linux-packaging`）完成 Ubuntu `.deb`/`.AppImage` 打包配置与 Linux 双语文档收口。 |
| 2026-12-29 | 第二阶段（AI 精讲修复） | 在 `fix/core-desktop-llm-explainer-ux` 修复单句 AI 精讲偶发输出一半解析失败及空卡片问题并全面升级交互：移除前端写死的 `maxTokens: 2048` 截断上限与 Prompt 冗余 `rawMarkdown` 字段、过滤 Gemini 2.5+ `thought: true` 思考片段、显式识别并报告 `MAX_TOKENS`/`length` 截断、拦截残缺截断 JSON 绝不写入坏缓存；新增 `LyricsEngine::test_llm_profile` 与「测试模型连通性（Hello 探活）」按钮（支持延迟与回复预览、中/日/英三语）；隐藏原始 JSON 流，点击歌词即刻展示星芒脉冲与微光骨架思考动画及失败重试按钮，并补全 Core 与桌面端 CI 单测。 | 实机验证「测试模型连通性」与 AI 精讲思考动画及完整解析，合入 `main` 后进入 Phase L4 打包收口。 |
| 2026-12-29 | 第二阶段（搜索候选弹窗） | 在 `fix/desktop-search-candidate-popover` 将手动搜词候选列表由内联平铺改造为内缩浮层弹出框（比底层容器窄一圈、独立阴影与清晰边框、带关闭按钮及减弱动效适配），支持点击外部空白区域、按 `Escape` 及切歌时自动收回。 | 进入 Phase L4（`feat/desktop-linux-packaging`）完成 Ubuntu `.deb`/`.AppImage` 打包配置与 Linux 双语文档收口。 |
| 2026-12-29 | 第二阶段（Linux L4） | 在 `feat/desktop-linux-packaging` 完成 Linux 打包与 Draft Release 自动化：启用 `tauri.conf.json` 打包元信息、新增 `tauri.linux.conf.json` 仅打包 `.deb` 与 `.AppImage` 并注入自定义 `.desktop` 模板及 `NoDisplay=true` 的 `org.lyricsanywhere.desktop.desktop` Portal 入口（本体零扩展冗余）、新增独立扩展打包脚本 `desktop/linux-gnome-extension/pack.sh`（自动编译 `gschemas.compiled`）、新增 `.github/workflows/release.yml`（支持 `v0.1.0-linux.1` Linux Draft Pre-release 并预留 Windows NSIS 开关与 `SHA256SUMS.txt`）、同步更新双语 Linux/README 文档，并完成本机 `.deb` 构建与 `dpkg-deb` 结构校验。 | 在本机 Ubuntu 26.04 实装 `.deb` 并完成全功能验收；确认无误后合入 `main` 并推送标签 `v0.1.0-linux.1` 触发 Draft Release 审核。 |
| 2026-12-29 | 第二阶段（SemVer 对齐） | 在 `chore/desktop-semver-prerelease-alignment` 将 `desktop/package.json`、`desktop/src-tauri/tauri.conf.json` 与 `desktop/src-tauri/Cargo.toml` 严格对齐至完整 SemVer 2.0.0 预发布版本号 `0.1.0-linux.1`，在 `.github/workflows/release.yml` 增加严格 SemVer 2.0.0 正则与完整版本号一致性校验，并在重推草稿标签时自动清理旧 Draft 避免残留旧文件名产物。 | 审核 GitHub Releases 中重新生成的 `v0.1.0-linux.1` Draft 产物并正式发布；后续正式版再升至 `0.1.0`。 |
| 2026-12-29 | 第二阶段（Win11 托盘语言） | 通过 WinRT `GlobalizationPreferences::Languages()` 补齐零 `unsafe` 的 Windows 11 系统显示语言自动识别（`platform/windows/mod.rs` + `tray.rs`，`fix/desktop-win11-tray-system-locale`），解决中文/日文 Windows 默认 `uiLocale="system"` 时系统托盘菜单回退为英文的问题。 | 切出 `feat/desktop-win11-gsmtc-priority` 实现 GSMTC 四级多播放器优先级与广告过滤。 |
| 2026-12-29 | 第二阶段（Win11 GSMTC 优先级） | 在 `feat/desktop-win11-gsmtc-priority` 将 Windows 11 GSMTC 会话选择升级为确定性四级优先级（播放中音乐软件 > 播放中其它软件 > 未播放音乐软件 > 其它会话），增补 `SessionsChanged` 监听、扩展主流 Windows 音乐播放器识别与 Spotify 广告过滤，并补齐单元测试。 | 切出 `feat/desktop-single-instance` 接入跨平台单实例防多开插件。 |
| 2026-12-29 | 第二阶段（单实例防多开） | 在 `feat/desktop-single-instance` 将 `tauri-plugin-single-instance` 置于 `desktop/src-tauri/src/lib.rs` 首位插件，二次启动或托盘后台态双击图标时自动唤起并聚焦已有主窗口，杜绝全局快捷键冲突与重复实例。 | 切出 `build/desktop-windows-packaging-v0.2.0` 补齐 Windows 11 NSIS 打包配置、双平台 Release 工作流与文档并升版至 `0.2.0`。 |
| 2026-12-29 | 第二阶段（Win11 打包 v0.2.0） | 在 `build/desktop-windows-packaging-v0.2.0` 新增 `desktop/src-tauri/tauri.windows.conf.json`（NSIS `currentUser` 免 UAC 安装、中/日/英向导语言、GPLv3 协议与 WebView2 引导）、将桌面端三处版本号严格对齐至 `0.2.0`（`core/` 保持 `0.1.0`）、完善 `.github/workflows/release.yml` 双平台 Release Notes 与 PowerShell 校验命令、同步更新双语 README 与 Windows 规范文档，并在本机实测构建 `LyricsAnywhere_0.2.0_x64-setup.exe`。 | 用户在本机 Windows 11 实装验收 `LyricsAnywhere_0.2.0_x64-setup.exe` 后推送 `v0.2.0` 标签触发双平台正式 Draft Release。 |
| 2026-12-29 | 第二阶段（NSIS 语言透传） | 在 `fix/desktop-win11-installer-locale-bridge` 新增 NSIS `NSIS_HOOK_POSTINSTALL` 钩子（`packaging/windows/installer-hooks.nsh`）与 `AppState::new` 一次性语言交接消费逻辑，使 Windows 安装向导中所选语言（`en`/`zh-CN`/`ja`）在首次启动时同步应用到主界面与系统托盘；补齐单元测试并重新打包 `LyricsAnywhere_0.2.0_x64-setup.exe`。 | 复测安装包选择 English 启动效果，确认后打标签 `v0.2.0` 发布双平台正式版。 |
| 2026-12-30 | 第二阶段半（路线图规划） | 拉取 Windows 11 + Linux 双平台正式版 `v0.2.0`（`0bd7889`），将双语 `README(.zh-CN).md` 焕新为带 Emoji 的生动排版并新增面向普通用户的「后续规划（Roadmap / TODO）」板块，同时在 `docs/TODO(.zh-CN).md` 中按实现难易程度与开发周期由易到难拆分 P1 自定义歌词导入 UI、P2 第三方歌词源接入与协议规范、P3 右键人工校正（`userdata.db` v2）、P4 中日英多语言扩展及第三阶段 Android 16+ 开发者详细待办清单（`docs/roadmap-and-readme-update`）。 | 建议优先切出 `feat/desktop-manual-lyrics-import-ui` 落地 P1 自定义歌词导入界面，或启动 P2 `feat/core-desktop-custom-lyrics-providers`。 |
| 2026-12-30 | 第二阶段半（P1） | 在 `feat/desktop-manual-lyrics-import-ui` 完成 P1 用户自定义歌词导入全链路：`userdata.db` 幂等升级 v2（保存歌名/歌手元数据）、新增 `ManualLyricsSummary` 与 `LyricsPreviewResult`（含 `[ti]`/`[ar]` 提取）、贯通 `preview_manual_lyrics` / `list_manual_lyrics` / `delete_manual_lyrics`（含离线预导入不抢占当前播放保护）、新增原生 `<dialog>` 弹窗 `ManualLyricsImportModal.svelte`（选文件/拖放/粘贴/实时解析预览）+ 手动徽章/恢复自动按钮 + 「词典与存储」已导入列表（中/日/英三语），并补齐双语 `README(.zh-CN).md` 中 `rustup` 与 Conda 从源码构建的详细步骤。 | 实机验收 P1 导入/恢复/管理交互后合入 `main`，随后切出 P2 分支（P1+P2+P3 全部完成后统一发布 `desktop v0.3.0` & `core v0.2.0`）。 |
| 2026-12-30 | 第二阶段半（P2） | 在 `feat/core-desktop-custom-lyrics-providers` 完成 P2 第三方歌词源接入与优先级排序全链路：发布双语开放协议规范 `docs/lyrics-provider-spec(.zh-CN).md`（HTTP 协议 v1 + 零依赖 Python 3 本地适配模板）、在 `CoreConfig` 新增 `LyricsProviderConfig` / `LyricsProviderTestResult`、实现经由 `NetClient` 的 `CustomHttpLyricProvider` 与可排序 `LrclibProvider` 及热更新/探活接口、补齐操作系统钥匙串密钥隔离（`lyrics-provider:{id}`）与掩码视图 `LyricsProviderView`，并在「代理与 AI 服务」页新增**歌词供应源与优先级**卡片（支持增删改查、上下调整优先级、启停开关与一键测试，中/日/英三语）。 | 在 `tauri dev` 实测自定义歌词源排序与探活（可配合 Python 参考适配器），确认后合入 `main` 并启动 P3（右键人工校正）。 |
| 2026-12-30 | 第二阶段半（P3） | 在 `feat/core-desktop-user-lyric-corrections` 完成 P3 右键歌词人工校正与持久化覆盖全链路：将 `userdata.db` 幂等升级至 schema v3（`user_annotation_overrides` 与 `user_translation_overrides`，与 `cache.db` 清理缓存物理隔离）、在 `ja_annotator` 与 `LyricsEngine` 实现最高优先级 `UserEdited > LlmRefined > Offline` 叠加及 `apply_line_correction` / `reset_line_overrides` / `list_user_override_lines` / `refresh_translation_view`（支持编辑原文安全派生至 `manual_lyrics` 并保留其余行覆盖、无翻译器时亦展示人工译文）、贯通 Tauri IPC 与前端桥接，并在「歌词与 AI 精讲」上线右键菜单 + 行内 `⋯` 按钮 + 原生 `<dialog>` `LineCorrectionModal.svelte`（实时 `<ruby>` 预览、逐分词假名、自定义罗马音、译文编辑、恢复默认与 **已校正** 徽章，中/日/英三语）。 | 在 `tauri dev` 实测右键校正原文/假名/罗马音/译文、清理缓存保留校正及恢复默认，确认后合入 `main` 并统一发布 `desktop v0.3.0` & `core v0.2.0`！ |
| 2026-12-30 | 第二阶段半（UI 焕新） | 在 `feat/desktop-ui-polish-v0.3` 完成 `v0.3.0` 发版前桌面端 UI 全面打磨：修复 `ManualLyricsImportModal` 与 `LineCorrectionModal` 受 Tailwind Preflight 影响贴左上角问题并实现标题栏自由拖动与双击回中、新增持久化手动侧边栏折叠（`204px` ↔ `68px` 极简图标栏）、在「外观」页新增 7 套浅/深双模式高对比度主题强调色（主窗与悬浮窗同步联动）、优化歌词面板头部紧凑布局，并对中/日/英全界面文案与连通性测试提示做极简瘦身；同步更新双语 UI 设计准则文档。 | 打标发布 `core-v0.2.0`，完成 Windows 11 端针对 P1/P2/P3 与新版 UI 的联调复测后，统一升版发布双平台 `desktop v0.3.0`。 |
| 2026-12-30 | Core v0.2.0 | 在 `chore/core-release-v0.2.0` 将 Rust Core 工作区（`lyrics-types`、`lyrics-core`、`lyrics-ffi`、`lyrics-cli`）版本号由 `0.1.0` 升至 `0.2.0`，同步刷新 `Cargo.lock` 与 `desktop/src-tauri/Cargo.lock`、完成 Core 全量 `clippy`/`test` 校验，合入 `main` 并推送附注标签 **`core-v0.2.0`**（涵盖 P1 自定义歌词元数据/预览、P2 自定义 HTTP 歌词源与优先级瀑布流、P3 `userdata.db` v3 用户注音/译文持久化覆盖）。 | 在 Windows 11 完成 P1/P2/P3 与新版 UI 的实机联调确认后，升版桌面端三处清单并推送 `v0.3.0` 标签发布双平台正式版。 |
| 2026-12-30 | Desktop v0.3.0 | Windows 11 与 Linux 双端完成 P1/P2/P3 与新版 UI 验收；在 `build/desktop-release-v0.3.0` 将桌面端三处清单（`desktop/package.json`、`desktop/src-tauri/tauri.conf.json`、`desktop/src-tauri/Cargo.toml`）严格对齐至 SemVer `0.3.0`，同步刷新 `desktop/src-tauri/Cargo.lock`、更新 `.github/workflows/release.yml` 发行说明及全部双语文档中的旧页签名称，合入 `main` 并推送附注标签 **`v0.3.0`** 触发双平台 Draft Release。 | 在 GitHub Releases 审核并正式发布 `v0.3.0` 产物；后续路线图为 P4 多语言学习扩展或第三阶段 Android 16+ 客户端。 |
