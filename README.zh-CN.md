# LyricsAnywhere

> 语言：[English](README.md) | **简体中文**

跨平台桌面/悬浮歌词与日语歌词学习伴侣（支持 **Windows 11**、**Linux 主流发行版**、**Android 16+**）。

解决在 Spotify 等无桌面歌词/无日文注音/译文不全平台上听日文歌的痛点：监听系统媒体播放状态、多级联网搜词与同步、日语汉字振假名（Furigana）与罗马音标注、第三方翻译与大模型（Gemini / ChatGPT / DeepSeek 等）单句语法词汇精讲。

---

## 架构总览

采用 **前后端分离 + Rust 共享核心** 的 Monorepo 架构：

- **`core/`**（已完成，标签 `core-v0.1.0`）：平台无关的 Rust 核心引擎（媒体时间轴同步、多级歌词检索、双库 SQLite 存储、统一代理网络、大型资源包管理、日语分词注音、第三方翻译与 LLM 精讲）
  - `core/lyrics-types`：公共跨端 DTO、错误码、事件定义（Tauri IPC & Android UniFFI 兼容）
  - `core/lyrics-core`：核心业务模块与 `LyricsEngine` 门面
  - `core/lyrics-ffi`：UniFFI 绑定层（供 Android Kotlin 调用）
  - `core/lyrics-cli`：无界面联调与验收 CLI 工具
- **`desktop/`**（当前推进，Windows 11 与 Linux 已就绪）：Tauri v2 + Svelte 5 + Vite + TypeScript 桌面端（Windows 11 + Linux `.deb`/`.AppImage` + 可选独立 GNOME Shell 46–50 扩展）
- **`android/`**（规划中）：Kotlin + Jetpack Compose 安卓端（Android 16+）

---

## 协作与多 Agent 快速上手必读

任何新成员或新会话 Agent 在修改代码前，**必须依次阅读以下核心文档**：

1. **[docs/PRD-and-standards.zh-CN.md](docs/PRD-and-standards.zh-CN.md)** ([English](docs/PRD-and-standards.md))：完整软件需求、系统架构、跨平台策略、编码规范、双语文档规则与 Git 分支管理规则
2. **[docs/core-contract.zh-CN.md](docs/core-contract.zh-CN.md)** ([English](docs/core-contract.md))：Core 各解耦模块职责、FFI 兼容性铁律与 v1 输入输出契约
3. **[docs/client-bridge-contract.zh-CN.md](docs/client-bridge-contract.zh-CN.md)** ([English](docs/client-bridge-contract.md))：全端通用前后端桥接契约与播放/暂停/切歌时序规范（平台专属规范：[Windows 11](docs/platforms/windows.zh-CN.md) · [Linux](docs/platforms/linux.zh-CN.md)）
4. **[docs/desktop-ui-guidelines.zh-CN.md](docs/desktop-ui-guidelines.zh-CN.md)** ([English](docs/desktop-ui-guidelines.md)) 与 **[docs/overlay-css-customization.zh-CN.md](docs/overlay-css-customization.zh-CN.md)** ([English](docs/overlay-css-customization.md))：桌面端 UI 设计准则、语义 Token 与悬浮窗外部 `custom-overlay.css` 定制参考
5. **[docs/TODO.zh-CN.md](docs/TODO.zh-CN.md)** ([English](docs/TODO.md))：实时更新的里程碑进度、待办任务清单与交接记录

---

## 本地开发环境（Rust via Conda）

```bash
conda activate lyrics-anywhere
rustc --version
cargo --version

# 格式化检查、静态检查与全量测试
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

---

## 开源协议

本项目基于 **GNU General Public License v3.0（`GPL-3.0-only`）** 开源，面向所有人免费使用；任何基于本项目二次开发并分发的衍生作品亦须按同等协议开源其源代码。完整协议文本见 [LICENSE](LICENSE)。
