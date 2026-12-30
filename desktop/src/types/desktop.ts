/**
 * Desktop-shell specific DTOs shared across Windows 11 and Linux Tauri v2 builds.
 * See `docs/platforms/windows.md` §3.
 */

import type {
  AnnotationResult,
  AnnotatorConfig,
  LlmKind,
  LyricDocument,
  LyricsProviderKind,
  NetConfig,
  SyncSnapshot,
  TrackIdentity,
  TranslationResult,
} from "./core";

export interface OverlayWindowState {
  visible: boolean;
  locked: boolean;
  alwaysOnTop: boolean;
}

export interface DesktopCapabilities {
  platform: "windows" | "linux";
  supportsClickThrough: boolean;
  supportsGlobalHotkeys: boolean;
  supportsSystemTray: boolean;
}

export type CloseBehavior = "hideToTray" | "quit";
export type UiLocalePreference = "system" | "zh-CN" | "ja" | "en";
export type ThemeMode = "system" | "light" | "dark";
export type AccentColor =
  | "indigo"
  | "sky"
  | "emerald"
  | "teal"
  | "rose"
  | "amber"
  | "graphite";

export interface DesktopUiSettings {
  showFurigana: boolean;
  showRomaji: boolean;
  showTranslation: boolean;
  layoutMode: "singleLine" | "doubleLine";
  fontFamily: string;
  fontSizePx: number;
  furiganaScale: number;
  activeTextColor: string;
  inactiveTextColor: string;
  strokeColor: string;
  strokeWidthPx: number;
  backgroundOpacity: number;
  autoHideWhenPaused: boolean;
  unlockHotkey: string;
  closeBehavior: CloseBehavior;
  uiLocale: UiLocalePreference;
  themeMode: ThemeMode;
  accentColor: AccentColor;
  sidebarCollapsed: boolean;
  ignoredMediaApps: string[];
}

export interface LlmProfileView {
  id: string;
  displayName: string;
  kind: LlmKind;
  baseUrl: string;
  model: string;
  temperature: number;
  maxTokens?: number;
  hasApiKey: boolean;
  apiKeyMasked?: string;
}

export type TranslatorView =
  | {
      provider: "llmBatch";
      llmProfileId: string;
      includeRubyRefinement: boolean;
    }
  | {
      provider: "azure";
      region: string;
      endpoint?: string;
      hasApiKey: boolean;
    }
  | {
      provider: "google";
      hasApiKey: boolean;
    }
  | {
      provider: "deepL";
      endpoint?: string;
      hasApiKey: boolean;
    }
  | {
      provider: "customHttp";
      providerId: string;
      endpoint: string;
      hasApiKey: boolean;
    };

export interface LyricsProviderView {
  id: string;
  displayName: string;
  kind: LyricsProviderKind;
  enabled: boolean;
  priority: number;
  baseUrl?: string;
  authHeaderName?: string;
  hasApiKey: boolean;
  apiKeyMasked?: string;
  supportsSearch: boolean;
}

export interface CoreSettingsView {
  network: NetConfig;
  annotator: AnnotatorConfig;
  targetLang: string;
  defaultLlmProfileId?: string;
  llmProfiles: LlmProfileView[];
  activeTranslator?: TranslatorView;
  lyricsProviders: LyricsProviderView[];
}

export interface DesktopBootstrapState {
  schemaVersion: number;
  capabilities: DesktopCapabilities;
  overlay: OverlayWindowState;
  uiSettings: DesktopUiSettings;
  customOverlayCss?: string;
  activeTrackFingerprint?: string;
  activeTrack?: TrackIdentity;
  lyrics?: LyricDocument;
  annotation?: AnnotationResult;
  translation?: TranslationResult;
  syncSnapshot?: SyncSnapshot;
}

export type DesktopEvent =
  | { event: "overlayStateChanged"; payload: OverlayWindowState }
  | { event: "uiSettingsChanged"; payload: DesktopUiSettings }
  | { event: "customOverlayCssChanged"; payload: string | null };

export const DEFAULT_UI_SETTINGS: DesktopUiSettings = {
  showFurigana: true,
  showRomaji: true,
  showTranslation: true,
  layoutMode: "doubleLine",
  fontFamily: '"Noto Sans JP", "Yu Gothic UI", "Meiryo", system-ui, sans-serif',
  fontSizePx: 28,
  furiganaScale: 0.48,
  activeTextColor: "#ffffff",
  inactiveTextColor: "rgba(255, 255, 255, 0.65)",
  strokeColor: "rgba(10, 14, 24, 0.92)",
  strokeWidthPx: 2,
  backgroundOpacity: 0.42,
  autoHideWhenPaused: false,
  unlockHotkey: "Ctrl+Alt+L",
  closeBehavior: "hideToTray",
  uiLocale: "system",
  themeMode: "system",
  accentColor: "indigo",
  sidebarCollapsed: false,
  ignoredMediaApps: [],
};
