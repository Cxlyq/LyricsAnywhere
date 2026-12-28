# LyricsAnywhere Core 接口契约与模块边界规范（v1）

> 语言：[English](core-contract.md) | **简体中文**
> **契约版本**：`CONTRACT_SCHEMA_VERSION = 1`
> **对应代码**：`core/lyrics-types/src/`
> 本文档定义 `lyrics-core` 各解耦模块的职责、Trait 边界及面向 Tauri v2 与 Android UniFFI 的输入/输出标准。

---

## 1. 跨端 FFI 与序列化兼容性铁律

1. **扁平数据类型**：公共 DTO 仅使用 `struct` / `enum` 与基础定长类型（`bool`、`u16`、`u32`、`u64`、`i64`、`f32`、`f64`、`String`、`Vec<T>`、`Option<T>`），禁用 `usize`/`isize`、泛型和生命周期参数。
2. **统一 JSON 风格**：所有 DTO 派生 `Serialize, Deserialize`，字段统一 `camelCase`，带负载枚举使用显式内部/相邻 tag（`#[serde(tag = "type", content = "data")]` 或 `#[serde(tag = "type")]`），确保 TypeScript / Kotlin / Rust 三端无歧义。
3. **时间基准统一**：
   - 墙上时间（`captured_at_ms`、`updated_at_ms`）：UTC 毫秒级 Unix 时间戳（`i64`）。
   - 曲目内位置与时长（`position_ms`、`duration_ms`、`start_ms`、`end_ms`）：非负毫秒数（`u64`）。
   - 时间偏移（`offset_ms`、`delta_ms`）：有符号毫秒数（`i64`，正值表示歌词提前，负值表示延迟）。
4. **错误边界统一**：对外所有错误均收口为 `CoreError { code: ErrorCode, message: String, retryable: bool, detail: Option<String> }`（报错文本必须为英文），绝不泄漏底层 crate 错误类型或敏感密钥。
5. **版本演进兼容**：遵循向前兼容原则——只增不删，新增字段必须为 `Option<T>` 或带 `#[serde(default)]`。

---

## 2. 模块解耦与输入/输出清单

```text
[ Platform Shell: Tauri v2 / Android Kotlin ]
          │  Commands (EngineApi)          ▲ Events (CoreEventListener)
          ▼                                │
┌──────────────────────────────────────────────────────────┐
│                 facade (LyricsEngine)                    │
│   生命周期管理 · CancellationToken 竞态取消 · 跨模块编排     │
└───┬──────────┬──────────┬──────────┬──────────┬──────────┘
    ▼          ▼          ▼          ▼          ▼
media_sync   lyrics   ja_annotator  assets  ai_service (translator + llm)
    │          │          │          │          │
    └──────────┴────┬─────┴──────────┴────┬─────┘
                    ▼                     ▼
       storage (cache.db + userdata.db)  net (HttpClient + Proxy)
```

---

### 模块 1：`lyrics-types`（公共契约层）
- **职责**：集中定义所有跨模块与跨端共享的 DTO、配置、错误码与事件枚举；不依赖网络、SQLite 或分词库。
- **核心类型分布**：
  - `error.rs`：`ErrorCode`、`CoreError`、`CoreResult<T>`
  - `config.rs`：`StoragePaths`、`StorageStats`、`CacheScope`、`ProxyScheme`、`ProxyConfig`、`NetConfig`、`AnnotatorConfig`、`CoreConfig`
  - `media.rs`：`TrackIdentity`、`PlaybackStatus`、`MediaPlaybackInput`、`SyncSnapshot`
  - `lyrics.rs`：`WordTiming`、`LyricLine`、`LyricDocument`、`LyricsQuery`、`ManualSearchQuery`、`LyricsSearchCandidate`
  - `ja.rs`：`RomajiStyle`、`AnnotationSource`、`AnnotationStatus`、`RubySegment`、`AnnotatedLine`、`LineRubyOverride`、`AnnotationResult`
  - `ai.rs`：`TranslatorConfig`、`IndexedText`、`TranslateRequest`、`TranslatedLine`、`TranslationResult`、`LlmKind`、`LlmProfile`、`ExplainLineRequest`、`VocabItem`、`GrammarPoint`、`LineExplanation`
  - `asset.rs`：`AssetKind`、`AssetState`、`AssetDescriptor`
  - `event.rs`：`CoreEvent`

---

### 模块 2：`net`（统一网络与代理层）
- **职责**：全局唯一 HTTP 客户端工厂，管理连接池、超时、退避重试与代理热更新。
- **核心 Trait / 接口**：
  - `NetClient::new(config: NetConfig) -> CoreResult<Self>`
  - `update_config(&self, config: NetConfig) -> CoreResult<()>`（运行中热切换代理，原子替换内部 Client）
  - `test_connectivity(&self, target_url: &str) -> CoreResult<u64>`（返回延迟 ms）
- **输入**：`NetConfig`（含 `ProxyConfig`: `Direct` / `System` / `Custom { scheme, host, port, username, password }`）
- **输出**：供 `lyrics`、`assets`、`translator`、`llm` 复用的受管 HTTP 请求能力。

---

### 模块 3：`storage`（双库三目录持久化层）
- **职责**：基于注入的 `StoragePaths` 管理两个物理隔离的 SQLite 数据库与目录统计。
- **物理划分**：
  1. `CacheStore` → `{cache_dir}/cache.db`
     - 表：`cached_lyrics`、`cached_annotations`、`cached_translations`、`cached_explanations`
     - **容错要求**：当 `cache.db` 被 Android 系统“清除缓存”或外部删除后，自动重建空表并返回 Cache Miss，不报错。
  2. `UserDataStore` → `{data_dir}/userdata.db`
     - 表：`track_preferences`（`offset_ms`、绑定歌词源 ID）、`manual_lyrics`（用户导入的 `.lrc`）、`saved_notes`（可选收藏词汇/笔记）
     - **零跨库外键**：与 `cache.db` 仅靠逻辑指纹 `track_fingerprint` 关联。
- **输入/输出**：按 `track_fingerprint` / `lyric_doc_id` 读写各实体、`clear_cache(CacheScope)` 以及 `StorageStats { cache_bytes, userdata_bytes, assets_bytes }`。

---

### 模块 4：`assets`（大型资源包生命周期管理模块）
- **职责**：管理下载、校验、热加载、内存卸载与磁盘删除（如 `vibrato` UniDic 词典）。
- **状态机**：
  `NotInstalled` ⇄ `Downloading` → `Verifying` → `Installed` ⇄ `Loading` ⇄ `Loaded`
- **输入**：
  - `list_assets() -> Vec<AssetDescriptor>`
  - `download_asset(asset_id, cancel_token)`（经由 `net` 代理下载到 `cache_dir/*.part` → 校验 SHA-256 → 原子移动至 `assets_dir`）
  - `import_local_asset(asset_id, src_path)`
  - `uninstall_asset(asset_id)`（**强制顺序**：先触发内存卸载钩子释放文件句柄，再删除磁盘文件，防止 Windows 文件锁报错）
- **输出**：实时发出 `CoreEvent::AssetDownloadProgress` 与 `CoreEvent::AssetStateChanged`。

---

### 模块 5：`media_sync`（媒体状态接收与时间轴同步引擎）
- **职责**：接收前端推送的媒体播放状态，处理切歌防抖、单调时钟插值、偏移计算与当前歌词行定位。
- **输入**：`MediaPlaybackInput`、当前 `LyricDocument`、`offset_ms` / `delta_ms`、当前时间 `now_ms`。
- **核心同步公式**：
  - 播放中：`effective_pos_ms = base_pos_ms + ((now_ms - base_captured_at_ms) as f64 * playback_rate) as i64 + offset_ms`
  - 暂停/停止：`effective_pos_ms = base_pos_ms + offset_ms`
- **输出**：`SyncSnapshot` 与切歌事件。

---

### 模块 6：`lyrics`（多级歌词检索与 LRC 解析模块）
- **职责**：曲目标题/歌手标准化清洗、指纹生成、多级瀑布流搜词、LRC / 逐字 LRC / 纯文本解析。
- **Trait 抽象**：
  ```rust
  #[async_trait]
  pub trait LyricProvider: Send + Sync {
      fn id(&self) -> &'static str;
      fn priority(&self) -> u32;
      async fn fetch_best(&self, query: &LyricsQuery, cancel: CancellationToken) -> CoreResult<Option<LyricDocument>>;
      async fn search(&self, query: &ManualSearchQuery, cancel: CancellationToken) -> CoreResult<Vec<LyricsSearchCandidate>>;
  }
  ```
- **多级优先级**：
  - L0：本地 `userdata.db`（手动导入 `.lrc`）→ `cache.db`（除非 `force_refresh = true`）
  - L1：`LrclibProvider`（先按标准化元信息 + 时长精确匹配，再降级模糊搜索）
  - L2：可插拔扩展源槽位
- **输入/输出**：`LyricsQuery` / `ManualSearchQuery` / 原始 `.lrc` 文本 → `LyricDocument` 或 `Vec<LyricsSearchCandidate>`。

---

### 模块 7：`ja_annotator`（日语形态素解析与注音模块）
- **职责**：基于 Vibrato（支持 `.dic` 与 Zstandard 压缩 `.dic.zst` 的 IPADIC/UniDic 词典）离线分词生成汉字精准对齐振假名（`RubySegment`）与 Hepburn/Kunrei 罗马音；支持热加载/热卸载、内存压力释放与三层优先级当て字精校融合。
- **优先级与融合规则（已冻结）**：
  1. 严格优先级：`UserEdited > LlmRefined > Offline`。
  2. 两阶段渐进渲染：`Offline` 离线底座毫秒级秒出，异步到来的 `LlmRefined` 仅按差异行局部覆盖。
  3. 安全守恒校验：严格校验 `concat(segments[].surface) == original_line.text`（防 LLM 改字/漏字幻觉，不通过则丢弃该行补丁并回退 `Offline`），并由 Core 按当前 `RomajiStyle` 统一重算罗马音。
  4. **前端唯一总开关**：`CoreConfig.annotator.enable_llm_refinement` 为暴露给设置页的唯一权威开关（支持 `update_annotator_config` 热切换）。`cache.db` 将离线底座与 LLM 精校结果分键缓存，开关来回切换即时生效且零重复计算。
- **生命周期接口**：
  - `load_from_file(asset_id, dict_path: &Path) -> CoreResult<()>`
  - `unload() -> CoreResult<Option<String>>`（立即释放内部分词器归还内存与文件句柄）
  - `is_loaded() -> bool`
- **输入/输出**：`&LyricDocument`、`RomajiStyle`、可选 `&[LineRubyOverride]` → `AnnotationResult`（词典未安装或已卸载时返回 `AnnotationStatus::DictionaryNotReady` 无损降级；非日文歌返回 `AnnotationStatus::NotApplicable`）。

---

### 模块 8：`translator`（第三方翻译适配模块）
- **职责**：统一整曲上下文批量翻译接口，抽象传统机翻与 LLM 整曲翻译。`LlmBatchTranslator` 自行构建整曲 Prompt 与行号校验，仅调用纯协议层 `llm::LlmProvider`。
- **Trait 抽象**：
  ```rust
  #[async_trait]
  pub trait TranslationProvider: Send + Sync {
      fn id(&self) -> &str;
      async fn translate_batch(&self, req: &TranslateRequest, include_ruby_refinement: bool, cancel: &CancellationToken) -> CoreResult<TranslationResult>;
  }
  ```
- **已实现适配器**：`LlmBatchTranslator`（行号对齐 JSON + 缺失兜底 + 随 `CoreConfig.annotator.enable_llm_refinement` 顺带返回当て字 `ruby_overrides`）、`AzureTranslator`、`GoogleTranslator`、`DeepLTranslator`、`CustomHttpTranslator`，以及独立轻量 `refine_ateji_with_llm`（仅发含汉字行）。
- **输入/输出**：`TranslateRequest` → `TranslationResult`（自动写入 `cache.db`；若开启 `enable_llm_refinement` 且返回了 `ruby_overrides`，由 `LyricsEngine` 自动接力调用 `apply_llm_ruby_overrides` 完成 M4 守恒融合）。

---

### 模块 9：`llm`（纯协议大模型通道与按需单句精讲模块）
- **严格分层**：
  - `llm::provider`（`LlmProvider`）：**纯协议传输层**（OpenAI 兼容 / Gemini 原生 / Anthropic + 增量 SSE 流式拆包，统一走 `NetClient` 全局代理），不含任何歌词或翻译业务 Prompt。
  - `llm::explainer`（`LyricExplainer`）：**严格按需触发**的单句语法/词汇精讲服务，仅用户点击歌词行发起 `ExplainLineRequest` 时调用，结果缓存于 `cache.db` 并支持 Markdown 容错降级。
- **Trait 抽象**：
  ```rust
  #[async_trait]
  pub trait LlmProvider: Send + Sync {
      fn profile_id(&self) -> &str;
      fn model(&self) -> &str;
      async fn complete_text(&self, req: &LlmCompletionRequest, cancel: &CancellationToken) -> CoreResult<String>;
      async fn stream_text(&self, req: &LlmCompletionRequest, on_chunk: StreamChunkCallback, cancel: &CancellationToken) -> CoreResult<String>;
  }
  ```
- **输入/输出**：`LlmProfile` + `ExplainLineRequest`（含 `prev_lines`/`next_lines` 上下文）→ 流式事件 `CoreEvent::ExplainStreamChunk` + 缓存的 `LineExplanation`。

---

### 模块 10：`facade`（`LyricsEngine` 门面）与 `lyrics-ffi`（Android UniFFI 导出层）
- **职责**：唯一对外状态机与调度中心，封装单曲 `CancellationToken` 快速切歌防竞态管线（`run_track_pipeline`）、事件广播与 `on_memory_pressure()` 内存压力释放钩子（对接 Android `onTrimMemory`）。
- **对外生命周期**：
  1. `LyricsEngine::new(config: CoreConfig, listener: Arc<dyn CoreEventListener>)`
  2. 运行期接收平台命令（`update_media_state`、`tick_sync`、`adjust_offset`、`set_offset`、`fetch_lyrics`、`search_lyrics_manual`、`select_lyrics_candidate`、`import_manual_lyrics`、`annotate_lyrics`、`apply_llm_ruby_overrides`、`translate_lyrics`、`refine_japanese_annotations`、`explain_line`、`update_network_config`、`test_connectivity`、`update_annotator_config`、`update_llm_profiles`、`update_active_translator`、`download_asset`、`load_asset`、`unload_asset`、`uninstall_asset`、`storage_stats`、`clear_cache`、`on_memory_pressure`、`run_track_pipeline` 等）
  3. 通过 `CoreEventListener::on_event(event: CoreEvent)` 向平台外壳推送状态变化。
- **Android Kotlin 绑定（`core/lyrics-ffi`）**：
  - 导出 `FfiLyricsEngine`（内嵌多线程 Tokio Runtime）、`FfiEventListener`（`on_event_json`）、`FfiStorageStats`、`FfiError` 与 `contract_schema_version()`。
  - 生成 Kotlin 绑定命令：
    ```bash
    cargo build -p lyrics-ffi
    cargo run -p lyrics-ffi --bin uniffi-bindgen -- generate \
      --library target/debug/liblyrics_ffi.so \
      --language kotlin \
      --out-dir android/bindings
    ```
