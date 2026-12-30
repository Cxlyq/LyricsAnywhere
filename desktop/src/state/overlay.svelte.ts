/**
 * Svelte 5 Runes state store for desktop overlay window state, capabilities, and UI settings.
 */

import { i18n } from "../i18n/index.svelte";
import {
  DEFAULT_UI_SETTINGS,
  type AccentColor,
  type DesktopBootstrapState,
  type DesktopCapabilities,
  type DesktopEvent,
  type DesktopUiSettings,
  type OverlayWindowState,
  type ThemeMode,
} from "../types/desktop";

const VALID_ACCENTS: ReadonlySet<string> = new Set<AccentColor>([
  "indigo",
  "sky",
  "emerald",
  "teal",
  "rose",
  "amber",
  "graphite",
]);

/**
 * Applies the selected accent color preset to `<html>` (`data-accent`) across both
 * Main and Overlay windows and mirrors it to `localStorage` for zero-FOUC startup.
 */
export function applyAccentColor(accent: AccentColor | string | undefined): void {
  if (typeof document === "undefined") return;
  const normalized: AccentColor =
    accent && VALID_ACCENTS.has(accent) ? (accent as AccentColor) : "indigo";
  document.documentElement.dataset.accent = normalized;

  if (!document.documentElement.classList.contains("overlay-root")) {
    try {
      localStorage.setItem("accent-color", normalized);
    } catch {
      // Ignore storage access restrictions.
    }
  }
}

/**
 * Applies a theme preference (`"system"` | `"light"` | `"dark"`) to `<meta name="color-scheme">`
 * and mirrors it to `localStorage` for zero-FOUC startup on the Main window.
 */
export function applyThemeMode(mode: ThemeMode | undefined): void {
  if (typeof document === "undefined") return;
  if (document.documentElement.classList.contains("overlay-root")) {
    return;
  }

  const normalized: ThemeMode =
    mode === "light" || mode === "dark" || mode === "system" ? mode : "system";
  const metaContent = normalized === "system" ? "light dark" : normalized;

  const meta = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
  if (meta) {
    meta.content = metaContent;
  }

  try {
    if (normalized === "system") {
      localStorage.removeItem("color-scheme");
    } else {
      localStorage.setItem("color-scheme", normalized);
    }
  } catch {
    // Ignore storage access restrictions.
  }
}

class OverlayStore {
  capabilities = $state<DesktopCapabilities>({
    platform: "windows",
    supportsClickThrough: true,
    supportsGlobalHotkeys: true,
    supportsSystemTray: true,
  });

  windowState = $state<OverlayWindowState>({
    visible: true,
    locked: false,
    alwaysOnTop: true,
  });

  uiSettings = $state<DesktopUiSettings>({ ...DEFAULT_UI_SETTINGS });
  customOverlayCss = $state<string | null>(null);

  hydrate(state: DesktopBootstrapState): void {
    this.capabilities = { ...state.capabilities };
    this.windowState = { ...state.overlay };
    this.uiSettings = { ...state.uiSettings };
    this.customOverlayCss = state.customOverlayCss ?? null;
    i18n.setPreference(this.uiSettings.uiLocale);
    applyThemeMode(this.uiSettings.themeMode);
    applyAccentColor(this.uiSettings.accentColor);
  }

  handleDesktopEvent(evt: DesktopEvent): void {
    if (evt.event === "overlayStateChanged") {
      this.windowState = { ...evt.payload };
    } else if (evt.event === "uiSettingsChanged") {
      this.uiSettings = { ...evt.payload };
      i18n.setPreference(this.uiSettings.uiLocale);
      applyThemeMode(this.uiSettings.themeMode);
      applyAccentColor(this.uiSettings.accentColor);
    } else if (evt.event === "customOverlayCssChanged") {
      this.customOverlayCss = evt.payload ?? null;
    }
  }
}

export const overlayStore = new OverlayStore();
