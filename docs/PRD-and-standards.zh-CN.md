# LyricsAnywhere 软件需求规格与工程开发标准

> 语言：[English](PRD-and-standards.md) | **简体中文**

本文档面向人类开发者与多 Agent 协同会话，定义项目的**完整功能需求、架构约束、平台适配策略、编码/语言规范与 Git 协作流程**。任何新功能开发与重构均须遵循本规范。

---

## 1. 产品背景与核心需求

### 1.1 痛点背景
在 Spotify 等音乐平台聆听日文歌曲时存在以下痛点：
- 日文汉字歌词缺乏**罗马音**与**平假名振假名（Furigana）**注释，无法跟唱与学习；
- 日译中翻译缺失或质量不佳，无法准确理解歌词含义；
- 部分小众日文曲目（同人、独立乐队、ACG、Vocaloid 等）平台未收录歌词；
- Spotify 全端缺乏类似网易云音乐的**桌面悬浮歌词**，无法边工作边看歌词。

### 1.2 六大核心功能需求
1. **媒体状态感知与歌词同步**：从系统获取当前播放歌曲名、歌手、专辑、时长、播放状态与播放进度，联网检索歌词并高精度同步播放（含本地时钟插值与每首歌独立时间偏移持久化）。
2. **第三方翻译 API 接入（BYOK）**：支持接入传统翻译 API（Azure、Google、DeepL、自定义 HTTP 端点）及轻量 LLM 整曲上下文翻译；本地缓存翻译结果以降低延迟与费用。
3. **第三方 LLM 大模型精讲（BYOK）**：支持主流大模型（Gemini、ChatGPT/OpenAI、DeepSeek 及任意 OpenAI 兼容端点/本地 Ollama），用户点击某句歌词时结合前后文提供**直译/意译、重点词汇拆解、语法点与口语变形解析**（支持流式输出）。
4. **日语注音（振假名 + 罗马音）**：支持离线形态素解析生成汉字平假名振假名（精准对齐汉字、不覆盖送假名）和平文式罗马音（Hepburn），并支持可选的 LLM 精校以修正日语歌词常见的艺术读音（当て字）。
5. **桌面/系统悬浮歌词**：支持无边框透明、置顶、文字描边/阴影高可读性、锁定后鼠标/触摸穿透及可靠解锁机制。
6. **跨平台支持**：
   - **Windows 11**（GSMTC + Win32 透明置顶穿透）
   - **Linux 主流发行版**（Ubuntu 等：MPRIS2 + X11 / Wayland 双模式适配，含 `wlr-layer-shell` 与 GNOME Wayland 降级/顶栏扩展方案）
   - **Android 16+ (API 36+)**（`NotificationListenerService` + `MediaController` + `WindowManager` 原生轻量悬浮窗 + 合规前台服务）

### 1.3 非功能性硬约束
- **全局代理模式**：所有对外网络请求（歌词搜索、资源下载、翻译 API、LLM API）必须经由统一网络层，支持 `Direct` / `System` / `HTTP` / `HTTPS` / `SOCKS5` 代理配置与热更新。
- **平台标准存储合规**：严格区分“可随时被系统/用户清空的缓存（`cache_dir`）”与“受保护用户数据（`data_dir`）”，确保 Android 在系统设置点击“清除缓存”时一键清净缓存且不丢失用户配置/偏移/手动歌词。
- **大型资源包可管理性**：软件本体保持简洁；大型离线文件（如 `vibrato` + UniDic 日语词典）通过独立资源管理模块支持前端按需下载（走代理 + SHA-256 校验）、热加载、**运行期卸载释放内存**以及安全卸载删除。

---

## 2. 总体技术架构

### 2.1 技术选型
- **核心引擎（`core/`）**：Rust（`tokio`、`reqwest`、`rusqlite`、`serde`、`vibrato`、`uniffi`）
- **桌面外壳（`desktop/`，推进中）**：Tauri v2（Rust + **Svelte 5** + Vite + TypeScript，追求极致轻量运行开销并利用 HTML `<ruby>` 实现高颜值振假名排版；系统差异隔离在 `desktop/src-tauri/src/platform/`）
- **安卓外壳（`android/`，规划中）**：Kotlin + Jetpack Compose（通过 UniFFI 调用 `core`，使用原生轻量 View 渲染悬浮窗）

### 2.2 Monorepo 目录结构

```text
LyricsAnywhere/
├── Cargo.toml                         # Rust Workspace 根配置
├── README.md / README.zh-CN.md        # 双语项目总入口
├── docs/
│   ├── PRD-and-standards.md           # 需求规格与工程开发标准（英文版）
│   ├── PRD-and-standards.zh-CN.md     # 本文件（简体中文同步版）
│   ├── core-contract.md               # Core 模块解耦与 v1 输入输出契约（英文版）
│   ├── core-contract.zh-CN.md         # Core 模块解耦与 v1 输入输出契约（简体中文同步版）
│   ├── client-bridge-contract.md      # 全端通用前后端桥接契约与时序规范（英文版）
│   ├── client-bridge-contract.zh-CN.md# 全端通用前后端桥接契约与时序规范（简体中文同步版）
│   ├── platforms/
│   │   ├── windows.md                 # Windows 11 Tauri v2 + Svelte 5 实现规范（英文版）
│   │   └── windows.zh-CN.md           # Windows 11 Tauri v2 + Svelte 5 实现规范（简体中文同步版）
│   ├── TODO.md                        # 实时开发进度与交接看板（英文版）
│   └── TODO.zh-CN.md                  # 实时开发进度与交接看板（简体中文同步版）
├── core/
│   ├── lyrics-types/                  # 公共 DTO、配置、错误码、事件（零重依赖）
│   ├── lyrics-core/                   # 核心引擎各子模块与 LyricsEngine 门面
│   ├── lyrics-ffi/                    # UniFFI 绑定导出层（面向 Android）
│   └── lyrics-cli/                    # 无界面联调与集成验收工具
├── desktop/                           # 推进中：Tauri v2 + Svelte 5 桌面端 (Win11 优先，预留 Linux)
├── android/                           # 未来：Kotlin Compose 安卓端 (Android 16+)
└── .github/workflows/                 # 自动化 CI 检查
```

### 2.3 双库三目录存储规范（路径依赖注入）
Core **禁止**自行推导 OS 路径，统一由平台外壳启动时传入 `StoragePaths`：

| 目录槽位 | Android 16+ | Linux (XDG) | Windows 11 | 存放内容 |
| :--- | :--- | :--- | :--- | :--- |
| `cache_dir` | `context.cacheDir` | `$XDG_CACHE_HOME/LyricsAnywhere` | `%LOCALAPPDATA%\LyricsAnywhere\cache` | `cache.db`（远程歌词/译文/注音/精讲缓存）、下载临时 `.part` 文件 |
| `data_dir` | `context.filesDir` | `$XDG_DATA_HOME/LyricsAnywhere` | `%APPDATA%\LyricsAnywhere\data` | `userdata.db`（手动导入 `.lrc`、每首歌 `offset_ms` 偏移、首选源绑定、收藏） |
| `assets_dir` | `context.noBackupFilesDir/assets` | `$XDG_DATA_HOME/LyricsAnywhere/assets` | `%LOCALAPPDATA%\LyricsAnywhere\assets` | 大型可管理资源包（如 UniDic 词典） |

> **安全边界**：API Key 等敏感密钥由平台外壳保存在系统安全凭据库（Windows Credential Manager / Linux Secret Service / Android Keystore），运行时通过配置对象注入 Core，Core **绝不**将明文 API Key 写入日志或 SQLite 缓存。

---

## 3. 代码可读性、语言与文档规范

1. **代码全英文铁律（强制）**：
   - 所有源代码文件（`*.rs`、后续 `*.ts`、`*.kt`、脚本与 CI 配置）中的**普通注释、文档注释（`///`、`//!`）、日志输出、报错文本及断言信息必须全部使用英文**。
   - 仅允许在单元测试夹具（如日文示例歌词）或英文文档注释的语言学简短举例中出现非英文字符。
2. **文档双语同步维护（强制）**：
   - 仓库内所有 Markdown 文档（`README` 与 `docs/` 下全部文档）**必须同步维护英文版（`*.md`）与简体中文版（`*.zh-CN.md`）**，并在文档顶部提供语言切换链接。
   - 任何修改规范、契约或 `TODO` 的提交必须在同一次 Commit 中同步更新中英文两份文档。
3. **严格模块解耦**：
   - 外部能力（歌词源、翻译器、LLM、存储、词典加载）全部以 Trait 抽象，禁止业务模块之间绕过公共契约直接耦合内部实现。
   - 任何模块禁止私自创建 `reqwest::Client`，所有网络请求必须使用 `net::NetClient`。
4. **禁止库代码 Panic**：
   - `lyrics-types`、`lyrics-core`、`lyrics-ffi` 生产代码中禁止使用 `.unwrap()` / `.expect()`（单元测试除外），所有可失败操作均须返回 `CoreResult<T>`。
5. **竞态与取消安全**：
   - 所有跨网络/耗时异步任务必须接受 `CancellationToken`，快速切歌或用户取消时立即中止过期任务，防止旧数据覆写新状态。
6. **每次提交前必跑检查**：
   - **核心引擎（`core/`）**：
     ```bash
     cargo fmt --all -- --check
     cargo clippy --workspace --all-targets -- -D warnings
     cargo test --workspace
     ```
   - **桌面端（`desktop/`，已接入 `.github/workflows/desktop-ci.yml` 强制门禁）**：
     ```bash
     pnpm --dir desktop check
     pnpm --dir desktop build
     cargo fmt --manifest-path desktop/src-tauri/Cargo.toml -- --check
     cargo clippy --manifest-path desktop/src-tauri/Cargo.toml --all-targets -- -D warnings
     cargo test --manifest-path desktop/src-tauri/Cargo.toml
     ```

---

## 4. Git 仓库与分支管理规范

### 4.1 仓库与分支原则
- **统一 Monorepo + 目录隔离**：`core`、`desktop`、`android` 共存于同一仓库，以保证 DTO 契约修改的原子性。**严禁**使用不同长期分支隔离不同平台或模块。
- **单一长期主干 `main`**：`main` 分支任何时刻都必须处于可编译、全测试通过状态；禁止直接在 `main` 上提交半成品。
- **可溯源任务分支（推送并保留）**：每个里程碑内的独立子模块或缺陷修复从 `main` 切出开发分支，**同步推送至 GitHub 远端**（`git push -u origin <branch>`），通过全部检查后使用 `--no-ff` 合并回 `main`；合并后**保留远端开发分支（不删除）**，以确保每个历史分支与合入记录均可完整溯源。

### 4.2 分支命名规范
格式：`<type>/<scope>-<short-desc>`
- `feat/core-net-proxy`、`feat/core-storage-dual-db`、`feat/core-lyrics-lrclib`、`feat/core-media-sync`、`feat/core-assets-manager`、`feat/core-ja-annotator`、`feat/core-ai-services`
- `fix/core-<issue>`、`refactor/core-<target>`、`docs/<topic>`

### 4.3 Commit Message 规范（Conventional Commits）
格式：`<type>(<scope>): <imperative English summary>`
- 允许的 `type`：`feat`、`fix`、`refactor`、`perf`、`test`、`docs`、`chore`、`build`、`ci`
- 常用 `scope`：`repo`、`core/types`、`core/net`、`core/storage`、`core/lyrics`、`core/sync`、`core/assets`、`core/ja`、`core/translator`、`core/llm`、`core/facade`、`core/ffi`、`core/cli`、`desktop`、`android`

### 4.4 版本 Tag 规范
按组件独立打标签：
- Core 里程碑：`core-v0.1.0`、`core-v0.2.0` …
- 客户端发版：`desktop-v0.1.0`、`android-v0.1.0`

---

## 5. 多 Agent / 多轮对话协同工作流

1. **开工前先读文档**：读取 `docs/TODO.md`（或中文版）确认当前里程碑与未完成项，读取 `docs/core-contract.md`（或中文版）确认目标模块的精确 I/O。
2. **契约先行**：若必须修改对外 DTO 或事件结构，须先更新 `core/lyrics-types` 和中英文版 `docs/core-contract`，再改实现。
3. **小步提交、同步更新双语 TODO**：每完成一个明确子任务，运行全套检查（`fmt` + `clippy` + `test`），同步更新 `docs/TODO.md` 与 `docs/TODO.zh-CN.md` 的进度勾选与「交接记录」，再执行规范 Git 提交。
4. **保持环境一致**：本机 Rust 工具链统一通过 Conda 环境 `lyrics-anywhere` 管理（`conda activate lyrics-anywhere`）。

---

## 6. 开源协议

本项目采用 **GNU General Public License v3.0（`GPL-3.0-only`）**（完整文本见 [LICENSE](../LICENSE)）：
- 面向所有人免费使用、学习、修改与分发。
- 强传染开源（Strong Copyleft）：基于本项目二次开发并分发的衍生项目也必须按照 GPLv3 开源其完整源代码。
