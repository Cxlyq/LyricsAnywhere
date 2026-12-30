# LyricsAnywhere 桌面端 UI 设计准则

> 语言：[English](desktop-ui-guidelines.md) | **简体中文**
> **视觉基调**：**Fluent 2 桌面布局秩序 × Linear / Apple 极简现代美学**
> **适用范围**：`desktop/` 下所有桌面端界面（Windows 11 与后续 Linux Tauri v2 + Svelte 5）

本文档定义 LyricsAnywhere 桌面端统一的设计系统、布局骨架、动效规范、无障碍底线与 Token 命名标准。后续所有桌面端 UI 迭代均应遵循本规范，确保主控制窗口与悬浮歌词窗风格一致、克制清爽且具备原生桌面质感。

---

## 1. 核心设计原则

1. **内容优先、界面克制**：歌词本体与 AI 精讲卡片是视觉主角；导航栏、分割线与功能按钮保持柔和收敛，不喧宾夺主。
2. **严格视口分层（禁止整窗联动滚动）**：主窗口采用固定 `100dvh` 的 App Shell（`overflow: hidden`），左侧导航栏与顶部标题栏固定不动，**仅内部内容面板各自独立滚动**。
3. **非打断式浮动反馈**：保存代理、切换歌词、清理缓存等轻提示以右下角浮动 Toast 呈现，不再通过顶部静态横幅挤动页面布局。
4. **优雅的窗口尺寸自适应**：从紧凑工具小窗（`>= 520px`）到宽屏双栏显示器，均通过 CSS `@container` 容器查询与侧边栏窄窗图标栏（Icon Rail）自动折叠实现自然适配。
5. **悬浮歌词窗“锁定即隐形”**：锁定或静置时保持纯净无边框歌词舞台；仅在解锁且鼠标悬停时，顶部平滑浮现毛玻璃浮动控制胶囊。

---

## 2. 色彩体系与层级（自动明暗 + 手动切换）

全部语义色彩 Token 统一定义在 `desktop/src/styles/tokens.css` 中，基于 `color-scheme: light dark` 与 `light-dark()`（附 `@media (prefers-color-scheme: dark)` 兼容回退）。主题切换（`"system"` | `"light"` | `"dark"`）同步更新 `<meta name="color-scheme">`，使原生表单控件、滚动条与界面配色零闪烁（无 FOUC）同步切换。

| Token | 用途 | 浅色模式（Light） | 深色模式（Dark） |
| :--- | :--- | :--- | :--- |
| `--surface-canvas` | 应用底层画布背景 | `#f5f6f8` | `#0b0e14` |
| `--surface-sidebar` | 左侧导航栏 / 图标栏背景 | `#eef0f4` | `#10141d` |
| `--surface-card` | 主卡片 / 分栏面板底色 | `#ffffff` | `#151a24` |
| `--surface-elevated` | 浮动胶囊、Toast、高亮控件 | `#ffffff` | `#1c2230` |
| `--surface-subtle` | 悬停底色、统计小格、输入框底色 | `#f1f3f6` | `#1a202c` |
| `--border-hairline` | 1px 极细结构分割线与卡片描边 | `rgba(15, 23, 42, 0.08)` | `rgba(241, 245, 249, 0.09)` |
| `--border-strong` | 输入框与交互按钮边框 | `rgba(15, 23, 42, 0.16)` | `rgba(241, 245, 249, 0.16)` |
| `--text-primary` | 标题、当前歌词、主要文案 | `#0f172a` | `#f1f5f9` |
| `--text-secondary` | 说明文本、译文、辅助提示 | `#475569` | `#94a3b8` |
| `--text-tertiary` | 元数据、时间戳、次级徽章 | `#64748b` | `#64748b` |
| `--accent` | 主按钮、当前导航项与歌词高亮（默认靛紫，内置 7 套预设） | `#4f46e5` | `#818cf8` |
| `--accent-soft` | 柔和品牌高亮填充 | `rgba(79, 70, 229, 0.10)` | `rgba(129, 140, 248, 0.16)` |
| `--accent-fg` | `--accent` 主按钮上的高对比度前景色 | `#ffffff` | `#ffffff`（亮色强调预设自动切换为 `#0f172a`） |
| `--danger` | 危险操作与退出按钮 | `#dc2626` | `#f87171` |
| `--success` | 已连接 / 播放中 / 词典已驻留 | `#16a34a` | `#4ade80` |

### 多套主题强调色预设（`<html data-accent>`）
用户可在 **外观（Appearance）** 中自由切换 **7 套同时针对浅色与深色模式调优对比度的强调色**（`indigo`、`sky`、`emerald`、`teal`、`rose`、`amber`、`graphite`），启动时经 `localStorage` 零闪烁回填，并实时同步到主窗口与悬浮窗进度条/控制按钮。

### 极简文案与去冗余原则
- 导航栏与顶部标题统一保持极简一词化（英文 **Lyrics / Appearance / Services / Storage**，中文 **歌词 / 外观 / 服务 / 存储**，日文 **歌詞 / 外観 / サービス / ストレージ**）。
- 卡片内按钮依托上下文简写（如「保存」「测试」「应用」），避免重复卡片标题；连通性测试成功时仅呈现状态与延迟（如 `连接正常（1656 ms）`），仅在失败时展示详细报错原因。
- 控件本身已清晰自解释时，避免堆砌大段引导提示文本。

### 对比度与无障碍底线
- 正文文本与背景对比度 **≥ 4.5:1**（WCAG AA）。
- 大字号标题、图标、焦点外框与滚动条滑块对比度 **≥ 3:1**。
- 键盘可访问性：所有交互控件必须具备清晰的 `:focus-visible` 焦点环（`2px solid var(--accent)`，`outline-offset: 2px`）。

---

## 3. 间距、圆角与排版规范

- **基准网格**：严格采用 **4px** 间距体系（`--space-1: 4px` 至 `--space-8: 32px`）。
- **圆角层级**：
  - 输入框与紧凑按钮：`--radius-sm: 8px`
  - 卡片与分栏面板：`--radius-md: 12px`
  - 浮动条、悬浮窗外壳、Toast：`--radius-lg: 16px`
  - 胶囊按钮、徽章：`--radius-pill: 999px`
- **字体栈与字形**：
  - 界面字体栈：`"Segoe UI Variable", "Segoe UI", "PingFang SC", "Hiragino Sans", "Yu Gothic UI", "Noto Sans JP", system-ui, sans-serif`。
  - 数值型读数（偏移毫秒、延迟、存储占用）统一启用等宽数字 `font-variant-numeric: tabular-nums`。
  - `<html lang>` 随当前解析后的界面语言（`zh-CN` / `ja` / `en`）自动切换，保证中日汉字字形正确渲染。

---

## 4. 布局骨架与响应式断点

### 4.1 固定视口 App Shell（`MainApp.svelte`）
- 外层容器：`height: 100dvh; overflow: hidden; display: grid; grid-template-columns: var(--sidebar-width) minmax(0, 1fr);`。
- **可折叠左侧栏（`204px` ↔ `68px` 图标栏）**：固定高度，包含顶部应用 Logo、4 个精简导航项与底部快捷操作区（锁定、隐藏、退出）。
  - 用户可在任意窗口宽度下通过顶栏左侧按钮手动折叠/展开侧边栏（状态持久化至 `ui-settings.json` 中的 `sidebarCollapsed`）；折叠后仅保留应用 Logo、导航图标与底部图标（保留 `aria-label` 与悬停 `title` 提示）。
  - 窗口宽度小于 `760px` 时仍自动折叠为 `68px` 紧凑图标栏。
- **右侧工作区**：顶部固定上下文标题栏（`54px`）+ 内部内容滚动容器（歌词双栏各自独立滚动；设置页单栏内部滚动）。
- **歌词与 AI 精讲双栏视图**：
  - 在工作区容器上启用 CSS `@container (max-width: 780px)` 容器查询。
  - 宽窗（`> 780px`）：左右双栏（`minmax(0, 1.15fr) minmax(0, 0.85fr)`），**歌词列表与 AI 精讲卡片各自独立滚动**，互不干扰。
  - 正在演唱的歌词行会在歌词列表容器内平滑自动居中跟随（`scrollIntoView({ behavior: "smooth", block: "center" })`）。
  - 窄窗（`<= 780px`）：自动优雅堆叠为上下单列布局，杜绝横向溢出与按钮挤压。

### 4.2 浮动控件、可拖动弹窗与 Toast 通知
- **居中且可拖动的子窗式弹窗（`ManualLyricsImportModal.svelte`、`LineCorrectionModal.svelte`）**：基于原生 `<dialog>` + `showModal()`，显式声明 `margin: auto`（抵消 Tailwind Preflight 清零）恢复视口居中，标题栏支持指针捕获自由拖动、视口边界防丢钳制与双击回中，并保留 `overscroll-behavior: contain` 及 WebKitGTK 轻触外部关闭兼容。
- **浮动偏移胶囊**：紧凑的 `-0.2s` / `0ms` / `+0.2s` 胶囊控件，统一用于歌词面板顶栏与悬浮窗工具栏。
- **浮动 Toast 容器（`ToastHost.svelte`）**：固定于右下角，采用原生 `popover="manual"`（带 `role="region"` 与 `aria-live="polite"` 语义），支持鼠标悬停/键盘聚焦时暂停自动关闭，并保留显式关闭按钮。

### 4.3 悬浮歌词窗（`OverlayApp.svelte`）
- 锁定 / 静置状态：纯净无边框歌词舞台，仅保留用户设定的背景透明度与清晰的高对比度文字描边和柔和投影，确保在深浅桌面壁纸或全屏视频上均清晰易读。
- 解锁悬停状态：顶部平滑淡入毛玻璃浮动控制胶囊（支持 `data-tauri-drag-region` 拖动），集成播放状态指示点、曲目名、时间偏移微调胶囊、锁定与设置按钮。
- 20Hz 同步隔离：行内进度条仅通过独立 `--line-progress` CSS 变量更新，确保 `<RubyLine>` 不在 20Hz 滴答下重复渲染。

---

## 5. 动效与滚动条克制规范

- **缓动曲线**：统一使用减速曲线 `cubic-bezier(0.2, 0, 0, 1)`。
- **时长规范**：微交互 `140ms`，浮动胶囊与 Toast 进出场 `180ms–220ms`。
- **减弱动态效果**：全面响应 `@media (prefers-reduced-motion: reduce)`，关闭非必要过渡动画。
- **滚动条美化**：使用标准 `scrollbar-width: thin` 与 `scrollbar-color`（附 `@supports not (scrollbar-color: auto)` WebKit 兼容回退），且严禁对 `scrollbar-color` 做过渡动画。
