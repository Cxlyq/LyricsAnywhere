# LyricsAnywhere 悬浮歌词窗口自定义 CSS 指南

> 语言：[English](overlay-css-customization.md) | **简体中文**
> **适用平台**：桌面端（`Windows 11` 与 `Linux` Tauri v2）

为了保持主界面简洁克制，LyricsAnywhere 不在设置页堆砌复杂的 CSS 编辑器，而是通过外部样式表 **`custom-overlay.css`** 为进阶用户开放接近完整的悬浮歌词视觉定制能力。

写入 `custom-overlay.css` 的样式**仅注入到悬浮歌词窗口**（绝不会影响主设置 / AI 精讲窗口），且在保存或删除文件后 **约 2 秒内自动热重载生效，无需重启软件**。

---

## 1. 文件存放位置与生效机制

在各平台受保护的 `data_dir` 目录下新建一个 UTF-8 编码的 **`custom-overlay.css`** 文件即可：

| 平台 | 文件路径 |
| :--- | :--- |
| **Linux** | `~/.local/share/LyricsAnywhere/custom-overlay.css` *（若设置了 `XDG_DATA_HOME`，则为 `$XDG_DATA_HOME/LyricsAnywhere/custom-overlay.css`）* |
| **Windows 11** | `%APPDATA%\LyricsAnywhere\data\custom-overlay.css` |

- **无文件零开销**：文件不存在或内容为空时，软件不做额外注入。
- **实时热重载**：软件运行期间，用任意编辑器（VS Code / Vim / 记事本等）编辑并保存 `custom-overlay.css`，约 2 秒内悬浮窗自动刷新样式。
- **一键还原默认**：删除、清空或重命名 `custom-overlay.css`，悬浮窗立即恢复内置默认样式。
- **大小安全限制**：单文件超过 **512 KiB** 时会被安全忽略，防止误放超大文件拖慢 WebView。

---

## 2. 样式优先级说明（无需到处写 `!important`）

悬浮窗的全部内置默认样式均封装在 CSS 级联层 `@layer la-overlay-defaults` 中，并通过 CSS 变量（`--la-*`）接收设置页的字体、字号、颜色与透明度配置。

根据现代 CSS Cascade Layers 规范，`custom-overlay.css` 中的普通（未分层）规则**优先级天然高于 `@layer la-overlay-defaults`**。因此你直接写普通单类选择器（如 `.la-overlay { background: transparent; }`）就能干净覆盖默认样式，**无需满篇加 `!important`**。

---

## 3. 悬浮窗 DOM 结构与稳定公共选择器

请只针对下方列出的 `.la-*` 类名与 `data-la-*` 属性编写样式。它们是长期稳定的主题契约，不会随内部 Svelte 编译哈希改变而失效。

```html
<main class="la-overlay"
      data-la-layout="singleLine | doubleLine"
      data-la-status="playing | paused | stopped"
      data-la-locked="true | false"
      data-la-hovered="true | false">

  <!-- 锁定穿透（data-la-locked="true"）时自动隐藏 -->
  <header class="la-capsule">
    <div class="la-track-pill">
      <span class="la-status-dot"></span>
      <span class="la-track-label">歌名 — 歌手</span>
    </div>
    <div class="la-capsule-actions">
      <div class="la-offset-controls">...</div>
      <!-- 锁定与设置按钮 -->
    </div>
  </header>

  <section class="la-stage">
    <div class="la-line-active">
      <div class="la-ruby-line is-active">
        <button class="la-lyric-text">
          <ruby class="la-ruby">夜<rt class="la-furigana">よる</rt></ruby>
          <span class="la-segment">に</span>
          <ruby class="la-ruby">駆<rt class="la-furigana">か</rt></ruby>
          <span class="la-segment">ける</span>
        </button>
        <p class="la-romaji">yoru ni kakeru</p>
        <p class="la-translation">奔向夜晚</p>
      </div>
    </div>

    <div class="la-progress-track">
      <div class="la-progress-fill"></div>
    </div>

    <!-- 仅在双行模式且存在下一句歌词时渲染 -->
    <div class="la-line-next">
      <div class="la-ruby-line is-inactive">...</div>
    </div>
  </section>
</main>
```

### 公共选择器清单

| 选择器 / 属性 | 作用说明 |
| :--- | :--- |
| `.la-overlay` | 悬浮窗根容器（`100dvh × 100%`），控制整体底板背景、圆角、边框与内边距。 |
| `[data-la-layout="singleLine" \| "doubleLine"]` | 当前单行 / 双行布局模式。 |
| `[data-la-status="playing" \| "paused" \| "stopped"]` | 当前播放状态（可用于暂停时调暗样式）。 |
| `[data-la-locked="true" \| "false"]` | 是否处于鼠标穿透锁定状态（例如锁定时隐藏背景底板）。 |
| `[data-la-hovered="true" \| "false"]` | 未锁定且鼠标悬停在悬浮窗上时为 `"true"`。 |
| `.la-capsule` | 顶部悬停控制胶囊（曲名、时间轴微调、锁定、设置按钮）。 |
| `.la-stage` | 歌词主舞台容器（Flex 布局，包含当前行、进度条与下一行）。 |
| `.la-line-active` | 当前高亮歌词行的外层槽位。 |
| `.la-line-next` | 下一句预览歌词行的外层槽位。 |
| `.la-ruby-line` | 单行歌词组件容器（同时带有 `.is-active` 或 `.is-inactive` 状态类）。 |
| `.la-lyric-text` | 主歌词文字容器，内部包含 `.la-ruby` 与 `.la-segment`。 |
| `.la-ruby` / `.la-furigana` | 汉字注音对应的 `<ruby>` 与平假名振假名 `<rt>` 元素。 |
| `.la-segment` | 非汉字/假名片段的 `<span>` 元素。 |
| `.la-romaji` | 罗马音行段落。 |
| `.la-translation` | 中文/目标语言翻译行段落。 |
| `.la-progress-track` / `.la-progress-fill` | 20 Hz 行内进度条轨道与动态填充条。 |
| `.la-placeholder` / `.la-music-note` | 状态提示文案与间奏 `♪ ♪ ♪` 占位元素。 |

### 内置 CSS 变量清单

| 变量名 | 作用域 | 说明 |
| :--- | :--- | :--- |
| `--la-bg-opacity` | `.la-overlay` | 设置页配置的背景透明度数值（`0..1`）。 |
| `--la-font-family` | `.la-ruby-line` | 设置页配置的字体栈。 |
| `--la-font-size` | `.la-ruby-line` | 当前行/非当前行计算后的字号（`px`）。 |
| `--la-rt-size` | `.la-ruby-line` | 振假名 `<rt>` 计算后的字号（`px`）。 |
| `--la-text-color` | `.la-ruby-line` | 当前行或非当前行文字颜色。 |
| `--la-stroke-width` | `.la-ruby-line` | 文字描边宽度（`px`）。 |
| `--la-stroke-color` | `.la-ruby-line` | 文字描边颜色。 |
| `--line-progress` | `.la-progress-fill` | 实时行内播放进度百分比（`0%`–`100%`，20 Hz 更新）。 |

---

## 4. 常用定制范例

### 范例 1：完全透明底板 + 日文衬线明朝体 + 暖色振假名

```css
/* 默认全透明，未锁定且鼠标移入时浮现半透明底板方便拖动 */
.la-overlay {
  background: transparent;
  border-radius: 18px;
}

.la-overlay[data-la-hovered="true"] {
  background: rgba(10, 14, 24, 0.45);
}

.la-lyric-text {
  font-family: "Noto Serif JP", "Yu Mincho", "Hiragino Mincho ProN", serif;
  color: #fff7ed;
  text-shadow:
    0 2px 14px rgba(0, 0, 0, 0.92),
    0 0 24px rgba(251, 146, 60, 0.35);
}

.la-furigana {
  color: #fdba74;
  font-weight: 500;
}

.la-translation {
  font-family: "Noto Sans CJK SC", "Microsoft YaHei", sans-serif;
  color: #e2e8f0;
}
```

### 范例 2：双行交错排版（类似 KTV / 网易云左-右交错）

```css
.la-overlay {
  background: rgba(9, 12, 20, 0.28);
  padding: 1rem 1.8rem;
}

.la-stage {
  align-items: stretch;
  gap: 0.6rem;
}

.la-line-active .la-ruby-line {
  align-items: flex-start;
  text-align: left;
}

.la-line-active .la-lyric-text {
  justify-content: flex-start;
}

.la-line-next .la-ruby-line {
  align-items: flex-end;
  text-align: right;
}

.la-line-next .la-lyric-text {
  justify-content: flex-end;
}

/* 隐藏行内进度条 */
.la-progress-track {
  display: none;
}
```

### 范例 3：日语竖排纵书歌词（`writing-mode: vertical-rl`）

先在未锁定状态下把悬浮窗拖动拉成细长竖条（例如贴在屏幕右侧），再将下方代码保存进 `custom-overlay.css`。现代 WebKitGTK 与 WebView2 会按标准日语纵书排版自动把 `<ruby>` 振假名显示在汉字**右侧**。

```css
.la-overlay {
  background: rgba(8, 10, 18, 0.36);
  padding: 1.25rem 0.9rem;
}

.la-stage {
  writing-mode: vertical-rl;
  text-orientation: mixed;
  flex-direction: column;
  justify-content: center;
  align-items: center;
  gap: 0.9rem;
}

.la-ruby-line {
  align-items: center;
  text-align: center;
  gap: 0.35rem;
}

.la-lyric-text {
  font-family: "Noto Serif JP", "Yu Mincho", "Hiragino Mincho ProN", serif;
  letter-spacing: 0.08em;
  line-height: 1.75;
}

/* 罗马音在竖排下会侧转 90°，纵书主题下建议隐藏以保持观感清爽 */
.la-romaji {
  display: none;
}

.la-translation {
  font-size: 0.85rem;
  opacity: 0.85;
}

/* 将横向进度条改为细长竖向进度条 */
.la-progress-track {
  width: 3px;
  height: min(320px, 68%);
}

.la-progress-fill {
  width: 100%;
  height: var(--line-progress, 0%);
  background: linear-gradient(180deg, #818cf8, #38bdf8);
  transition: height 55ms linear;
}
```

---

## 5. 编写规范与排障建议

- **避免永久隐藏 `.la-capsule`**：建议保留未锁定悬停时（`[data-la-hovered="true"]`）的顶部控制胶囊，方便随时拖动窗口、微调偏移或锁定。
- **避免使用全局通配重置（如 `* { all: unset; }`）**：请将规则限定在 `.la-*` 类名下，以免破坏 `<ruby>` 对齐或拖动区域。
- **注意 20 Hz 性能**：`--line-progress` 播放时会以每秒最多 20 次的频率更新，请勿给 `.la-progress-fill` 添加高开销滤镜或复杂阴影动画。
- **快速恢复**：如果调试 CSS 时不慎把歌词改透明或超出可视区域，直接删除或重命名 `custom-overlay.css`，约 2 秒内即自动恢复默认外观。
