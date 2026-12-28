# LyricsAnywhere Desktop UI Design Guidelines

> Language: **English** | [简体中文](desktop-ui-guidelines.zh-CN.md)
> **Visual Direction**: **Fluent 2 Desktop Layout Discipline × Linear / Apple Minimal Modern Aesthetic**
> **Scope**: All desktop surfaces under `desktop/` (Windows 11 & Linux Tauri v2 + Svelte 5)

This document defines the canonical design system, layout architecture, motion discipline, accessibility floor, and token naming rules for the LyricsAnywhere desktop application. Every UI change must follow these rules so the main control window and floating lyrics overlay feel cohesive, calm, and native.

---

## 1. Design Principles

1. **Calm Content First**: Lyrics and AI language explanations are the primary content; navigation chrome, borders, and controls recede into subtle surfaces.
2. **Strict Viewport Ownership (No Whole-Window Scrolling)**: The main window uses a fixed `100dvh` App Shell (`overflow: hidden`). The left navigation sidebar and top page header remain pinned while **only inner content panes scroll independently**.
3. **Floating, Non-Disruptive Feedback**: Transient confirmations (saved proxy, switched lyrics, cache cleared) float in a bottom-right Toast region rather than shifting layout via static top banners.
4. **Effortless Resize Adaptation**: Every workspace view adapts smoothly from compact utility windows (`>= 520px`) to wide dual-pane monitors using CSS `@container` queries and responsive sidebar rail collapse.
5. **Overlay Invisibility When Locked**: The floating lyrics overlay behaves as a pure borderless lyric stage when locked or idle; interactive controls emerge only as a frosted floating capsule on hover while unlocked.

---

## 2. Color System & Elevation Hierarchy

All colors are defined as semantic CSS custom properties in `desktop/src/styles/tokens.css` using `color-scheme: light dark` and `light-dark()` (with `@media (prefers-color-scheme: dark)` fallback). Theme overrides (`"system"` | `"light"` | `"dark"`) update `<meta name="color-scheme">` so native form controls, scrollbars, and tokens stay synchronized without FOUC.

| Token | Role | Light Mode | Dark Mode |
| :--- | :--- | :--- | :--- |
| `--surface-canvas` | App canvas / behind cards | `#f5f6f8` | `#0b0e14` |
| `--surface-sidebar` | Navigation sidebar / rail | `#eef0f4` | `#10141d` |
| `--surface-card` | Primary card / pane surface | `#ffffff` | `#151a24` |
| `--surface-elevated` | Floating capsules, toasts, active pills | `#ffffff` | `#1c2230` |
| `--surface-subtle` | Hover fill, inset stat boxes, inputs | `#f1f3f6` | `#1a202c` |
| `--border-hairline` | 1px structural dividers & card outlines | `rgba(15, 23, 42, 0.08)` | `rgba(241, 245, 249, 0.09)` |
| `--border-strong` | Input borders, interactive outlines | `rgba(15, 23, 42, 0.16)` | `rgba(241, 245, 249, 0.16)` |
| `--text-primary` | Headings, active lyrics, primary labels | `#0f172a` | `#f1f5f9` |
| `--text-secondary` | Descriptions, translations, hints | `#475569` | `#94a3b8` |
| `--text-tertiary` | Metadata, timestamps, subtle badges | `#64748b` | `#64748b` |
| `--accent` | Primary actions, active nav & lyric focus | `#4f46e5` | `#818cf8` |
| `--accent-soft` | Tinted active backgrounds | `rgba(79, 70, 229, 0.10)` | `rgba(129, 140, 248, 0.16)` |
| `--danger` | Destructive & Quit actions | `#dc2626` | `#f87171` |
| `--success` | Connected / Playing / Active in RAM | `#16a34a` | `#4ade80` |

### Contrast & Accessibility Floor
- Normal text: **≥ 4.5:1** contrast against its surface (WCAG AA).
- Large text, UI icons, focus rings, and scrollbar thumbs: **≥ 3:1** contrast.
- Keyboard navigation: Every interactive control must show a clear `:focus-visible` outline (`2px solid var(--accent)`, `outline-offset: 2px`).

---

## 3. Spacing, Radius & Typography Scale

- **Base Grid**: Strict **4px** spacing tokens (`--space-1: 4px` through `--space-8: 32px`).
- **Corner Radii**:
  - Inputs & compact buttons: `--radius-sm: 8px`
  - Cards & split panels: `--radius-md: 12px`
  - Floating bars, overlay shell, toasts: `--radius-lg: 16px`
  - Capsules, badges, pills: `--radius-pill: 999px`
- **Typography**:
  - UI font stack: `"Segoe UI Variable", "Segoe UI", "PingFang SC", "Hiragino Sans", "Yu Gothic UI", "Noto Sans JP", system-ui, sans-serif`.
  - Numeric readouts (offsets, latencies, storage bytes) use `font-variant-numeric: tabular-nums`.
  - `<html lang>` dynamically tracks the resolved UI locale (`zh-CN` / `ja` / `en`) so Han/Kanji glyph variants render accurately.

---

## 4. Layout Architecture & Responsive Breakpoints

### 4.1 Fixed-Viewport App Shell (`MainApp.svelte`)
- Outer container: `height: 100dvh; overflow: hidden; display: grid; grid-template-columns: var(--sidebar-width) minmax(0, 1fr);`.
- **Sidebar (`236px`)**: Fixed height with pinned brand header, middle navigation items, and bottom quick-action cluster (Overlay Lock, Overlay Show/Hide, Quit).
  - Below `760px` viewport width, the sidebar automatically compacts into a **68px icon rail** (`aria-label` + `title` tooltips preserved) so main content stays generous.
- **Workspace Column**: Fixed top context header (`56px`) + scrollable workspace body (`min-height: 0; overflow: hidden` for split panes or `overflow-y: auto` for settings tabs).
- **Lyrics & AI Explainer Split View**:
  - Uses a CSS `@container (max-width: 780px)` query on the workspace container.
  - Wide (`> 780px`): 2-column side-by-side layout (`minmax(0, 1.15fr) minmax(0, 0.85fr)`), **each panel with its own independent internal scroll area** so scrolling lyrics never moves the AI Explainer or sidebar.
  - Active lyric line automatically centers smoothly inside the lyrics scroll area (`scrollIntoView({ behavior: "smooth", block: "center" })`) while respecting user manual scrolling.
  - Narrow (`<= 780px`): Cleanly stacks vertically with a scrollable container.

### 4.2 Floating Controls & Toasts
- **Floating Offset Pill**: Compact pill control (`-0.2s` | `0ms` | `+0.2s`) docked cleanly in the panel header / overlay capsule.
- **Toast Host (`ToastHost.svelte`)**: Fixed bottom-right stack using native `popover="manual"` (with accessible `role="region"` and `aria-live="polite"`), pause-on-hover/focus auto-dismiss, and explicit Dismiss button.

### 4.3 Floating Lyrics Overlay (`OverlayApp.svelte`)
- Locked / Idle: Pure borderless lyric stage with user-configured `backgroundOpacity` and high-contrast text outline + subtle drop shadow for legibility over any desktop wallpaper or full-screen video.
- Unlocked Hover: Floating frosted-glass capsule fades in cleanly at the top (`data-tauri-drag-region`) containing track status dot, title/artist, timing offset pills, Lock button, and Settings button.
- 20 Hz Sync Isolation: Progress bar binds only `--line-progress` on a dedicated GPU-friendly layer so `<RubyLine>` never re-renders at 20 Hz.

---

## 5. Motion & Scrollbar Discipline

- **Easing**: Decelerate curve `cubic-bezier(0.2, 0, 0, 1)` for entrances/hover reveals.
- **Durations**: Micro-interactions `140ms`, floating capsule & toast transitions `180ms–220ms`.
- **Reduced Motion**: Wrap animations and smooth scrolling in `@media (prefers-reduced-motion: reduce)` fallbacks (`transition: none`, `animation: none`).
- **Scrollbars**: Styled via standard `scrollbar-width: thin` and `scrollbar-color` (with `@supports not (scrollbar-color: auto)` WebKit fallback); never animate `scrollbar-color`.
