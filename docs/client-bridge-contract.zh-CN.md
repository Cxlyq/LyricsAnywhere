# LyricsAnywhere 跨端前后端桥接契约与播放时序规范（v1）

> 语言：[English](client-bridge-contract.md) | **简体中文**
> **契约版本**：`CONTRACT_SCHEMA_VERSION = 1`
> **适用范围**：全端通用（**Windows 11** / **Linux** / **Android 16+**，不含特定操作系统实现细节）
> **各平台专属实现规范**：[Windows 11（Tauri v2 + Svelte 5）](platforms/windows.zh-CN.md) · [Linux Ubuntu 26.04 LTS](platforms/linux.zh-CN.md) · *Android 16+（规划中）*

本文档定义任意 LyricsAnywhere 客户端的 **跨端通用前后端交互契约、传输数据结构与核心运行时序模型**（正常播放、暂停/恢复/Seek/偏移微调、切歌与快速切歌防抖），作为桌面端与移动端并行开发的统一依据。

---

## 1. 全端通用三层客户端架构

无论目标操作系统为何，所有客户端均严格遵守以下三层职责边界：

```text
[ 宿主操作系统服务：系统媒体会话 / 安全凭据库 / 悬浮窗能力 / 标准存储目录 ]
                                    │
                                    ▼
┌─────────────────────────────────────────────────────────────────────────┐
│ 平台外壳 Platform Shell（桌面端：Tauri v2 Rust | 安卓端：Kotlin + UniFFI）│
│  • 启动注入 StoragePaths，从系统钥匙串读取 API Key 内存注入 Core           │
│  • 采集系统媒体锚点 -> 调用 engine.update_media_state()                   │
│  • 运行 Sync Ticker -> 定时调用 engine.tick_sync()                       │
│  • 监听 CoreEvent -> 触发 run_track_pipeline 并转发事件至展示层           │
│  • 缓存当前最新状态快照，供新打开/重建的视图一键水合                        │
└─────────────────────────┬────────────────────────────▲──────────────────┘
                          │ 下行推送事件 (CoreEvent)     │ 上行命令/调用
                          ▼                            │
┌─────────────────────────────────────────────────────────────────────────┐
│ 展示层 UI（桌面端：WebView Svelte 5 | 安卓端：Compose / 原生 View）       │
│  • 纯渲染与交互：悬浮歌词、设置页、资源包管理、单句 AI 精讲                 │
│  • 对所有下行事件强制执行防脏数据归属守卫                                  │
└─────────────────────────────────────────────────────────────────────────┘
```

---

## 2. 平台外壳必须履行的 5 项通用职责

为保证 `LyricsEngine` 在 Windows、Linux、Android 上行为完全一致，任何平台外壳都**必须**满足以下约定：

1. **路径与密钥注入**：
   - 启动时按操作系统规范注入 `StoragePaths`（`cache_dir` / `data_dir` / `assets_dir`，详见 [PRD-and-standards.zh-CN.md §2.3](PRD-and-standards.zh-CN.md)）。
   - API Key 仅保存在系统安全凭据库，运行时读取并内存注入 `CoreConfig`，严禁写入日志或 SQLite。
2. **由 `CoreEvent::TrackChanged` 驱动单曲管线**：
   - 除启动后的第一首歌外，所有后续切歌都会经过 `MediaSyncEngine` 的 **250ms 防抖窗口**（`DEFAULT_TRACK_DEBOUNCE_MS`），且通常在 **`engine.tick_sync()`** 中到期提交，而非在 `update_media_state()` 返回时立刻提交。
   - 因此平台外壳**必须**监听 `CoreEvent::TrackChanged`（而非仅检查 `update_media_state` 的返回值），收到后立刻获取 `let cancel = engine.current_track_cancel_token()` 并异步派生 `engine.run_track_pipeline(&track, &cancel)`。
3. **`LyricsLoaded` 后补一次 `tick_sync()`**：
   - `LyricsEngine::fetch_lyrics`、`select_lyrics_candidate`、`import_manual_lyrics` 绑定歌词并发出 `LyricsLoaded` 后不会主动发出 `SyncTick`。
   - 外壳在收到 `CoreEvent::LyricsLoaded` 后**必须**主动调用一次 `engine.tick_sync()`，确保即使此时歌曲处于**暂停状态**，前端也能立刻定位当前高亮行。
4. **Sync Ticker 驱动与空闲去重**：
   - 多数系统媒体接口（尤其是 Spotify）仅在起播、暂停、Seek 或切歌时推送一次**稀疏锚点**，不会每秒推送进度。
   - 外壳须在播放状态为 `Playing` **或**存在待防抖切歌时，以约 50ms（20Hz）频率调用 `engine.tick_sync()`。
   - 处于稳态 `Paused` / `Stopped`（且无待防抖切歌）时，外壳应暂停 Ticker 或对相同的 `SyncSnapshot` 去重，避免空耗 CPU 与 IPC 带宽。
5. **多视图/生命周期水合快照（`BootstrapState`）**：
   - 桌面端中途打开设置/精讲窗口、重载悬浮窗，或 Android 重建 Activity/悬浮窗时，此前的 `TrackChanged` / `LyricsLoaded` 早已发完。
   - 外壳须在内存中保留最新的 `activeTrack`、`lyrics`、`annotation`、`translation`、`syncSnapshot`，提供单一初始化接口供视图启动时一键水合。

---

## 3. 核心下行推送事件契约（`CoreEvent`）

`LyricsEngine` 发出的全部异步事件统一按 `#[serde(tag = "event", content = "payload", rename_all = "camelCase")]` 编码（定义见 `core/lyrics-types/src/event.rs`）：

```json
{
  "event": "<eventName>",
  "payload": { ... }
}
```

| `event` 标识 | 触发时机 | `payload` 类型 | 前端必做动作 |
| :--- | :--- | :--- | :--- |
| `trackChanged` | 首次起播或切歌经 250ms 防抖稳定后 | `{ trackFingerprint: string, track: TrackIdentity }` | 切换曲目信息；**立即清空**旧歌歌词/注音/译文；进入加载态 |
| `lyricsLoaded` | 瀑布流搜词、手动选词或导入 `.lrc` 完成后 | `LyricDocument` | 校验 `trackFingerprint` 归属；存储歌词并记录 `activeLyricDocId = doc.id` |
| `annotationReady` | 离线 Vibrato 注音完成，**或** LLM 当て字覆盖融合完成（同一首歌可能触发 **2 次**） | `AnnotationResult` | 校验 `lyricDocId` 归属；按 `lineIndex` 渲染振假名/罗马音；`dictionaryNotReady` 时无损降级 |
| `translationReady` | 整曲批量翻译完成（命中缓存或调远程 API） | `TranslationResult` | 校验 `lyricDocId` 归属；按 `lineIndex` 叠加双语译文 |
| `syncTick` | 定时插值、播放状态变更、Seek 或偏移调整 | `SyncSnapshot` | 校验 `trackFingerprint` 归属；高亮 `activeLineIndex`、预览 `nextLineIndex`、更新 `lineProgress` |
| `explainStreamChunk` | 用户点击某句触发 LLM 精讲时的流式增量分片 | `{ requestId: string, deltaText: string }` | 校验 `requestId` 一致后追加流式文本 |
| `explainCompleted` | LLM 单句精讲完成并结构化解析（或命中缓存） | `LineExplanation` | 校验 `requestId` 一致后渲染结构化精讲卡片 |
| `assetDownloadProgress` | 大型资源包（词典）下载进度更新 | `{ assetId: string, downloadedBytes: number, totalBytes?: number, speedBps: number }` | 刷新下载进度条与实时速率 |
| `assetStateChanged` | 资源包状态机流转（未安装/下载中/校验中/已安装/加载中/已加载/失败） | `{ assetId: string, state: AssetState }` | 更新资源管理页操作按钮状态 |
| `errorOccurred` | 非致命异步错误（如无歌词、代理失败、限流） | `CoreError` | 展示本地化提示或兜底引导（如引导手动搜词） |

### 3.1 前端强制防脏数据归属守卫

由于跨进程/FFI 事件队列存在异步延迟，被取消的旧歌管线在极端情况下仍可能有残余事件晚到。所有端的前端状态管理**必须**实现以下归属守卫：

1. **收到 `trackChanged`**：
   - 更新 `activeTrackFingerprint = payload.trackFingerprint`；
   - 立即重置 `activeLyricDocId = null`、`lyrics = null`、`annotation = null`、`translation = null`；
   - 关闭或标记失效当前的单句精讲面板。
2. **收到 `lyricsLoaded(doc)`**：
   - 若 `doc.trackFingerprint !== activeTrackFingerprint` 直接丢弃；
   - 否则保存 `lyrics = doc` 并设置 `activeLyricDocId = doc.id`。
3. **收到 `annotationReady(res)` / `translationReady(res)`**：
   - 若 `res.lyricDocId !== activeLyricDocId` 直接丢弃；
   - 注意渐进式两阶段注音：同一 `lyricDocId` 会先收到 `source: "offline"`（毫秒级），数秒后若开启 LLM 精校会再收到 `source: "llmRefined"`，前端平滑替换即可，不得整页闪烁。
4. **收到 `syncTick(snap)`**：
   - 若 `snap.trackFingerprint !== activeTrackFingerprint` 直接丢弃；
   - `activeLineIndex` 为空代表前奏、间奏（`pos >= endMs`）或非同步纯文本歌词（`!lyrics.isSynced`）。
5. **收到 `explainStreamChunk` / `explainCompleted`**：
   - 若 `payload.requestId !== activeExplainRequestId` 直接丢弃。

---

## 4. 核心传输数据结构速查（`CONTRACT_SCHEMA_VERSION = 1`）

所有 JSON 字段名均为 **`camelCase`**，值为 `None` 的可选字段在序列化时默认省略。权威源码位于 `core/lyrics-types/src/`。

### 4.1 媒体与同步（`media.rs`）
- `PlaybackStatus`：`"playing" | "paused" | "stopped"`
- `TrackIdentity`：`{ title, artist, album?, durationMs?, sourceApp }`
- `MediaPlaybackInput` *（外壳 → Core）*：`{ track?, status, positionMs, playbackRate, capturedAtMs }`
- `SyncSnapshot` *（Core → UI）*：`{ trackFingerprint, status, currentPositionMs, activeLineIndex?, nextLineIndex?, lineProgress, appliedOffsetMs }`

### 4.2 歌词文档（`lyrics.rs`）
- `WordTiming`：`{ startMs, endMs?, text }`
- `LyricLine`：`{ index, startMs?, endMs?, text, embeddedTranslation?, words? }`
- `LyricDocument`：`{ id, trackFingerprint, sourceProvider, isSynced, lines, rawLrc?, languageHint? }`
- `ManualSearchQuery`：`{ keyword, artist? }`
- `LyricsSearchCandidate`：`{ candidateId, sourceProvider, title, artist, album?, durationMs?, isSynced }`

### 4.3 日语注音（`ja.rs`）
- `RomajiStyle`：`"hepburn" | "kunrei"`
- `AnnotationSource`：`"offline" | "llmRefined" | "userEdited"`
- `AnnotationStatus`：`"ready" | "dictionaryNotReady" | "notApplicable"`
- `RubySegment`：`{ surface, furigana?, romaji, isKanji }`
  - 守恒不变量：一行内所有 `segments[].surface` 拼接结果严格等于 `LyricLine.text`。
- `AnnotatedLine`：`{ lineIndex, segments, fullRomaji, source }`
- `AnnotationResult`：`{ lyricDocId, status, lines }`

### 4.4 翻译与 LLM 精讲（`ai.rs`）
- `TranslatorConfig` *（内部标签字段 `"provider"`）*：
  - `{ provider: "llmBatch", llmProfileId, includeRubyRefinement? }`
  - `{ provider: "azure", apiKey, region, endpoint? }`
  - `{ provider: "google", apiKey }`
  - `{ provider: "deepL", apiKey, endpoint? }`
  - `{ provider: "customHttp", providerId, endpoint, apiKey? }`
- `TranslationResult`：`{ lyricDocId, providerId, targetLang, lines: Array<{ lineIndex, text }>, rubyOverrides? }`
- `LlmKind`：`"openAiCompatible" | "geminiNative" | "anthropic"`
- `LlmProfile`：`{ id, displayName, kind, baseUrl, apiKey, model, temperature, maxTokens? }`
- `ExplainLineRequest`：`{ requestId, lyricDocId, track, targetLineIndex, targetLine, prevLines, nextLines, targetLang, llmProfileId?, stream? }`
- `LineExplanation`：`{ requestId, lyricDocId, targetLineIndex, literalTranslation, idiomaticTranslation, vocabulary: VocabItem[], grammarPoints: GrammarPoint[], culturalNote?, rawMarkdown }`

### 4.5 配置、资源与错误（`config.rs`、`asset.rs`、`error.rs`）
- `ProxyConfig` *（内部标签字段 `"mode"`）*：`{ mode: "direct" } | { mode: "system" } | { mode: "custom", scheme: "http" | "https" | "socks5", host, port, username?, password? }`
- `NetConfig`：`{ proxy, connectTimeoutMs, requestTimeoutMs, maxRetries, userAgent }`
- `AnnotatorConfig`：`{ romajiStyle, autoLoadOnJapaneseTrack, enableLlmRefinement, preferredDictionaryId?, idleUnloadSecs }`
- `CacheScope`：`"all" | "lyrics" | "annotations" | "translations" | "explanations"`
- `StorageStats`：`{ cacheBytes, userdataBytes, assetsBytes }`
- `AssetState` *（内部标签字段 `"status"`）*：`notInstalled` | `downloading { downloadedBytes, totalBytes? }` | `verifying` | `installed { installedBytes }` | `loading` | `loaded { installedBytes }` | `failed { reason }`
- `AssetDescriptor`：`{ id, kind: "japaneseDictionary", displayName, description, version, expectedBytes, sha256, state }`
- `ErrorCode`（`SCREAMING_SNAKE_CASE`）：`INVALID_CONFIG`、`STORAGE_ERROR`、`NETWORK_ERROR`、`PROXY_ERROR`、`PROVIDER_ERROR`、`RATE_LIMITED`、`UNAUTHORIZED`、`LYRICS_NOT_FOUND`、`LYRICS_PARSE_ERROR`、`ASSET_ERROR`、`DICTIONARY_NOT_READY`、`CANCELLED`、`INTERNAL_ERROR`
- `CoreError`：`{ code, message, retryable, detail? }`

---

## 5. 播放 / 暂停 / 切歌通用时序模型

### 5.1 场景一：启动与正常播放（含渐进式两阶段注音）

```mermaid
sequenceDiagram
    autonumber
    participant Media as 宿主媒体会话
    participant Shell as 平台外壳
    participant Core as LyricsEngine (Rust Core)
    participant UI as 展示层 UI

    Note over UI,Shell: 1. 界面挂载与状态水合
    UI->>Shell: 订阅 CoreEvent + 拉取 BootstrapState
    Shell-->>UI: 返回当前状态快照

    Note over Media,Core: 2. 首次检测到曲目播放（无防抖，立即提交）
    Media->>Shell: 播放状态锚点 (Track A, Playing, pos=8000ms)
    Shell->>Core: update_media_state(MediaPlaybackInput)
    Core->>Core: 立即提交 Track A + 查 userdata.db 恢复单曲 offset_ms
    Core-->>Shell: CoreEvent::TrackChanged(fpA, Track A)
    Core-->>Shell: CoreEvent::SyncTick(pos=8000, activeLine=null)
    Shell-->>UI: 转发 trackChanged + syncTick
    UI->>UI: 设置 activeTrackFingerprint=fpA，进入歌词加载态

    Note over Shell,Core: 3. TrackChanged 触发异步单曲管线
    Shell->>Core: 异步派生 run_track_pipeline(Track A, cancel_A)
    Core->>Core: fetch_lyrics (L0 -> L1 -> L2) + set_active_lyrics
    Core-->>Shell: CoreEvent::LyricsLoaded(docA)
    Shell->>Core: tick_sync()（立刻重算当前高亮行）
    Shell-->>UI: 转发 lyricsLoaded + syncTick(activeLine=0)
    UI->>UI: 渲染原歌词并高亮第 0 行

    Core->>Core: 按配置自动加载日语词典 + annotate_lyrics(docA)
    Core-->>Shell: CoreEvent::AnnotationReady(docA, source="offline")
    Shell-->>UI: 转发 annotationReady（阶段一：毫秒级离线振假名+罗马音）

    opt 已配置翻译器
        Core->>Core: translate_lyrics(docA, cancel_A)
        Core-->>Shell: CoreEvent::TranslationReady(docA)
        Shell-->>UI: 转发 translationReady（叠加双语译文）
        opt enableLlmRefinement=true 且返回 rubyOverrides
            Core->>Core: apply_llm_ruby_overrides（原文守恒校验融合）
            Core-->>Shell: CoreEvent::AnnotationReady(docA, source="llmRefined")
            Shell-->>UI: 转发 annotationReady（阶段二：无闪烁覆盖当て字读音）
        end
    end

    Note over Shell,UI: 4. 正常播放期间的持续时间轴同步
    loop 播放中每 ~50ms (20Hz)
        Shell->>Core: tick_sync()
        Core->>Core: pos = base_pos + (now - base_captured_at) * rate + offset
        Core->>Core: 二分查找 activeLineIndex / nextLineIndex / lineProgress
        Core-->>Shell: CoreEvent::SyncTick(snapshot)
        Shell-->>UI: 转发 syncTick
        UI->>UI: 更新高亮行、间奏态与行内进度
    end
```

### 5.2 场景二：暂停 / 暂停期偏移微调 / Seek 与恢复 / 停止

```mermaid
sequenceDiagram
    autonumber
    participant Media as 宿主媒体会话
    participant Shell as 平台外壳
    participant Core as LyricsEngine (Rust Core)
    participant UI as 展示层 UI

    Note over Media,UI: A. 暂停播放
    Media->>Shell: 播放锚点 (Paused, pos=19000ms)
    Shell->>Core: update_media_state(Paused, pos=19000ms)
    Core->>Core: 冻结插值公式: effective_pos = base_pos + offset
    Core-->>Shell: CoreEvent::SyncTick(status="paused", pos=19000)
    Shell->>Shell: 暂停或去重 20Hz Ticker（无待防抖切歌时）
    Shell-->>UI: 转发 syncTick（冻结高亮行，进入暂停视觉态）

    Note over UI,Core: B. 暂停期间用户微调歌词偏移（例如 +200ms）
    UI->>Shell: 命令 adjust_offset(+200)
    Shell->>Core: adjust_offset(200)
    Core->>Core: 持久化写入 userdata.db + 基于冻结位置立刻重算
    Core-->>Shell: CoreEvent::SyncTick(pos=19200, appliedOffsetMs=+200)
    Shell-->>UI: 转发 syncTick（暂停态下也能实时预览偏移效果）

    Note over Media,UI: C. 拖动进度条 (Seek) 或恢复播放
    Media->>Shell: 播放锚点 (Playing, pos=45000ms, capturedAt=t2)
    Shell->>Core: update_media_state(Playing, pos=45000ms, capturedAt=t2)
    Core->>Core: 同状态且 capturedAt < base_captured_at 时丢弃防乱序；否则刷新锚点
    Core-->>Shell: CoreEvent::SyncTick(status="playing", pos=45200, activeLine=12)
    Shell->>Shell: 恢复 20Hz Ticker
    Shell-->>UI: 转发 syncTick（立刻跳转第 12 行并继续推进）

    Note over Media,UI: D. 播放器退出 / 无活跃会话
    Media->>Shell: 无活跃媒体会话 (track=None, Stopped)
    Shell->>Core: update_media_state(track=None, Stopped)
    Core-->>Shell: CoreEvent::SyncTick(status="stopped")
    Shell->>Shell: 停止 Ticker
    Shell-->>UI: 转发 syncTick（待机或自动隐藏悬浮窗）
```

### 5.3 场景三：切歌与连续快速切歌（250ms 防抖 + 取消竞态）

```mermaid
sequenceDiagram
    autonumber
    participant Media as 宿主媒体会话
    participant Shell as 平台外壳
    participant Core as LyricsEngine (Rust Core)
    participant OldTask as 旧歌异步管线 (Track A)
    participant UI as 展示层 UI

    Note over Core,OldTask: Track A 播放中（假设其翻译请求尚未返回）

    Media->>Shell: t=0ms 切歌至 Track B
    Shell->>Core: update_media_state(Track B)
    Core->>Core: 写入 pending_track(B, first_seen=0ms)，暂不切换
    Core-->>Shell: SyncTick（仍保持 Track A）

    Media->>Shell: t=120ms 再次快速切至 Track C（< 250ms 防抖窗口）
    Shell->>Core: update_media_state(Track C)
    Core->>Core: 覆盖 pending_track(C, first_seen=120ms)；Track B 被彻底丢弃

    Note over Shell,Core: 播放器不再推送新事件，由 Ticker 触发防抖到期
    Shell->>Core: t=370ms tick_sync() (已过 250ms >= 250ms)
    Core->>Core: 提交 Track C + 清空旧歌 active_lyrics
    Core->>Core: rotate_track_cancel_token()
    Core--xOldTask: cancel_A.cancel()（立即中止 Track A 的网络/LLM 请求）
    Core->>Core: 查 userdata.db 恢复 Track C 的历史 offset_ms
    Core-->>Shell: CoreEvent::TrackChanged(fpC, Track C)
    Core-->>Shell: CoreEvent::SyncTick(fpC, activeLine=null, offset=persisted)

    Shell-->>UI: 转发 trackChanged(fpC) + syncTick(fpC)
    UI->>UI: 更新 activeTrackFingerprint=fpC，立即清空 Track A 歌词/注音/译文

    Shell->>Core: 异步派生 run_track_pipeline(Track C, cancel_C)
    Note over OldTask,UI: 即使极端情况下 Track A 有残余事件已在队列中晚到：
    OldTask--)UI: (迟到事件) translationReady(docA)
    UI->>UI: 归属守卫校验 docA !== activeLyricDocId -> 直接丢弃！

    Core-->>Shell: Track C 依次发出 lyricsLoaded(docC) -> annotationReady -> translationReady
    Shell-->>UI: 转发并正常渲染 Track C
```
