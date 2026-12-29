# LyricsAnywhere Floating Overlay Custom CSS Guide

> Language: **English** | [简体中文](overlay-css-customization.zh-CN.md)
> **Applies To**: Desktop (`Windows 11` & `Linux` Tauri v2)

LyricsAnywhere keeps the Settings GUI intentionally minimal while giving power users full visual control over the floating lyrics overlay through an external stylesheet: **`custom-overlay.css`**.

Styles placed in `custom-overlay.css` are **injected exclusively into the floating overlay window** (never into the Main Settings / AI Explainer window) and **hot-reload automatically within ~2 seconds** whenever you save or delete the file.

---

## 1. File Location & Lifecycle

Create a UTF-8 file named **`custom-overlay.css`** inside your platform's protected `data_dir`:

| Platform | File Path |
| :--- | :--- |
| **Linux** | `~/.local/share/LyricsAnywhere/custom-overlay.css` *(or `$XDG_DATA_HOME/LyricsAnywhere/custom-overlay.css`)* |
| **Windows 11** | `%APPDATA%\LyricsAnywhere\data\custom-overlay.css` |

- **Zero overhead when unused**: If the file does not exist or is empty, LyricsAnywhere loads no extra styles.
- **Live hot-reload**: Edit and save `custom-overlay.css` in any text editor while LyricsAnywhere is running — the overlay updates automatically within ~2 seconds without restarting.
- **Instant reset**: Delete, empty, or rename `custom-overlay.css` to restore the built-in look immediately.
- **Size safety limit**: Files larger than **512 KiB** are ignored safely to protect WebView memory.

---

## 2. Cascade Rules (Why `!important` Is Not Needed)

All built-in overlay styles are declared inside a CSS Cascade Layer (`@layer la-overlay-defaults`) and consume GUI settings via CSS custom properties (`--la-*`).

Because unlayered CSS rules in `custom-overlay.css` **always take precedence over `@layer la-overlay-defaults`** per the CSS Cascade specification, simple single-class selectors (e.g., `.la-overlay { background: transparent; }`) override built-in styles cleanly **without `!important`**.

---

## 3. Stable Public DOM Structure & Selectors

Only target the `.la-*` classes and `data-la-*` attributes listed below. These identifiers are part of LyricsAnywhere's stable theming contract and are decoupled from internal Svelte scoped class hashes.

```html
<main class="la-overlay"
      data-la-layout="singleLine | doubleLine"
      data-la-status="playing | paused | stopped"
      data-la-locked="true | false"
      data-la-hovered="true | false">

  <!-- Hidden automatically when data-la-locked="true" -->
  <header class="la-capsule">
    <div class="la-track-pill">
      <span class="la-status-dot"></span>
      <span class="la-track-label">Title — Artist</span>
    </div>
    <div class="la-capsule-actions">
      <div class="la-offset-controls">...</div>
      <!-- Lock & Settings buttons -->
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

    <!-- Rendered when layoutMode === "doubleLine" and a next line exists -->
    <div class="la-line-next">
      <div class="la-ruby-line is-inactive">...</div>
    </div>
  </section>
</main>
```

### Selector Reference

| Selector / Attribute | Purpose |
| :--- | :--- |
| `.la-overlay` | Root overlay container (`100dvh × 100%`), background backdrop, border radius, and padding. |
| `[data-la-layout="singleLine" \| "doubleLine"]` | Reflects the active Single-Line / Double-Line layout setting. |
| `[data-la-status="playing" \| "paused" \| "stopped"]` | Reflects current playback status (useful for dimming/styling paused lyrics). |
| `[data-la-locked="true" \| "false"]` | Reflects click-through lock state (e.g., remove border/background when locked). |
| `[data-la-hovered="true" \| "false"]` | `"true"` when the pointer hovers over an unlocked overlay. |
| `.la-capsule` | Top hover control bar (track title, offset nudge, lock, and settings buttons). |
| `.la-stage` | Main lyrics flex stage holding active line, progress bar, and next line. |
| `.la-line-active` | Wrapper slot around the currently active lyric line. |
| `.la-line-next` | Wrapper slot around the upcoming preview lyric line. |
| `.la-ruby-line` | Inner container for one lyric line (`.is-active` or `.is-inactive`). |
| `.la-lyric-text` | Primary lyric text line containing `.la-ruby` / `.la-segment` children. |
| `.la-ruby` / `.la-furigana` | `<ruby>` and `<rt>` elements for Kanji Furigana annotations. |
| `.la-segment` | Plain Kana / non-Kanji text spans inside `.la-lyric-text`. |
| `.la-romaji` | Romanized pronunciation paragraph. |
| `.la-translation` | Translated lyric paragraph. |
| `.la-progress-track` / `.la-progress-fill` | 20 Hz intra-line progress track and moving fill bar. |
| `.la-placeholder` / `.la-music-note` | Status messages (`LyricsAnywhere Ready`, `Searching...`) and instrumental `♪ ♪ ♪` cue. |

### Built-In CSS Custom Properties

| Variable | Scope | Description |
| :--- | :--- | :--- |
| `--la-bg-opacity` | `.la-overlay` | Numeric `0..1` backdrop opacity from Overlay Settings. |
| `--la-font-family` | `.la-ruby-line` | Font stack from Overlay Settings. |
| `--la-font-size` | `.la-ruby-line` | Computed active/inactive font size in `px`. |
| `--la-rt-size` | `.la-ruby-line` | Computed Furigana `<rt>` font size in `px`. |
| `--la-text-color` | `.la-ruby-line` | Active or inactive text color from Overlay Settings. |
| `--la-stroke-width` | `.la-ruby-line` | Text stroke width in `px`. |
| `--la-stroke-color` | `.la-ruby-line` | Text stroke color. |
| `--line-progress` | `.la-progress-fill` | Real-time intra-line progress percentage (`0%`–`100%`, updated at 20 Hz). |

---

## 4. Example Recipes

### Recipe 1: Pure Transparent Background + Custom Japanese Serif & Furigana Accent

```css
/* Completely transparent overlay when locked; subtle frame while unlocked and hovered */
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

### Recipe 2: Staggered Dual-Line Layout (KTV / NetEase Style)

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

.la-progress-track {
  display: none;
}
```

### Recipe 3: Vertical Japanese Lyrics (`writing-mode: vertical-rl`)

Resize the unlocked overlay into a tall vertical strip (e.g., on the right edge of your screen), then drop this into `custom-overlay.css`. Modern WebKitGTK and WebView2 natively position `<ruby>` Furigana to the **right** of vertical Kanji per Japanese vertical typesetting conventions.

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

/* Romaji rotates 90° in vertical-rl; hide it for a clean traditional vertical aesthetic */
.la-romaji {
  display: none;
}

.la-translation {
  font-size: 0.85rem;
  opacity: 0.85;
}

/* Turn the horizontal progress track into a sleek vertical progress bar */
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

## 5. Best Practices & Troubleshooting

- **Do not hide `.la-capsule` permanently when unlocked**: Keep `.la-capsule` visible on hover (`[data-la-hovered="true"]`) so you can always drag, nudge offset, or lock the window.
- **Avoid global resets like `* { all: unset; }`**: Scope your selectors under `.la-*` so `<ruby>` layout and drag regions continue working properly.
- **20 Hz Performance**: Never attach heavy `filter: blur(...)` or expensive animations to `.la-progress-fill`, as `--line-progress` updates up to 20 times per second during playback.
- **Recovery**: If an experimental rule makes the overlay invisible or unclickable, simply delete or rename `custom-overlay.css` — the overlay automatically reverts within ~2 seconds.
