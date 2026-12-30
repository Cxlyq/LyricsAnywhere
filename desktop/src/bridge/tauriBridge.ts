/**
 * Production Tauri v2 IPC implementation of [`DesktopBridge`].
 */

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AnnotationResult,
  AssetDescriptor,
  CoreEvent,
  LineExplanation,
  LlmConnectivityResult,
  LyricDocument,
  LyricsPreviewResult,
  LyricsProviderTestResult,
  LyricsSearchCandidate,
  ManualLyricsSummary,
  StorageStats,
} from "../types/core";
import type {
  CoreSettingsView,
  DesktopBootstrapState,
  DesktopEvent,
} from "../types/desktop";
import type { DesktopBridge, UnsubscribeFn } from "./client";

export function createTauriBridge(): DesktopBridge {
  return {
    isMock: false,

    async onCoreEvent(handler): Promise<UnsubscribeFn> {
      const unlisten = await listen<CoreEvent>("core-event", (evt) => {
        handler(evt.payload);
      });
      return unlisten;
    },

    async onDesktopEvent(handler): Promise<UnsubscribeFn> {
      const unlisten = await listen<DesktopEvent>("desktop-event", (evt) => {
        handler(evt.payload);
      });
      return unlisten;
    },

    getBootstrapState: () => invoke<DesktopBootstrapState>("get_bootstrap_state"),
    getCustomOverlayCss: () => invoke<string | null>("get_custom_overlay_css"),
    adjustOffset: (deltaMs) => invoke<number>("adjust_offset", { deltaMs }),
    setOffset: (offsetMs) => invoke<number>("set_offset", { offsetMs }),

    refetchLyrics: (forceRefresh) =>
      invoke<LyricDocument>("refetch_lyrics", { forceRefresh }),
    searchLyricsManual: (query) =>
      invoke<LyricsSearchCandidate[]>("search_lyrics_manual", { query }),
    selectLyricsCandidate: (track, providerId, candidateId) =>
      invoke<LyricDocument>("select_lyrics_candidate", {
        track,
        providerId,
        candidateId,
      }),
    importManualLyrics: (track, rawLrc) =>
      invoke<LyricDocument>("import_manual_lyrics", { track, rawLrc }),
    previewManualLyrics: (rawLrc) =>
      invoke<LyricsPreviewResult>("preview_manual_lyrics", { rawLrc }),
    listManualLyrics: () => invoke<ManualLyricsSummary[]>("list_manual_lyrics"),
    deleteManualLyrics: (trackFingerprint) =>
      invoke<void>("delete_manual_lyrics", { trackFingerprint }),
    applyLineCorrection: (request) =>
      invoke<LyricDocument>("apply_line_correction", { request }),
    resetLineOverrides: (lyricDocId, lineIndex) =>
      invoke<void>("reset_line_overrides", { lyricDocId, lineIndex }),
    listUserOverrideLines: (lyricDocId) =>
      invoke<number[]>("list_user_override_lines", { lyricDocId }),

    explainLine: (request) =>
      invoke<LineExplanation>("explain_line", { request }),
    cancelExplain: (requestId) => invoke<void>("cancel_explain", { requestId }),
    refineJapaneseAnnotations: (lyricDocId) =>
      invoke<AnnotationResult>("refine_japanese_annotations", { lyricDocId }),

    listAssets: () => invoke<AssetDescriptor[]>("list_assets"),
    downloadAsset: (assetId) => invoke<void>("download_asset", { assetId }),
    cancelAssetDownload: (assetId) =>
      invoke<boolean>("cancel_asset_download", { assetId }),
    importLocalAsset: (assetId, srcPath) =>
      invoke<void>("import_local_asset", { assetId, srcPath }),
    loadAsset: (assetId) => invoke<void>("load_asset", { assetId }),
    unloadAsset: (assetId) => invoke<void>("unload_asset", { assetId }),
    uninstallAsset: (assetId) => invoke<void>("uninstall_asset", { assetId }),

    getStorageStats: () => invoke<StorageStats>("get_storage_stats"),
    clearCache: (scope) => invoke<void>("clear_cache", { scope }),

    getCoreSettingsView: () => invoke<CoreSettingsView>("get_core_settings_view"),
    updateNetworkConfig: (netConfig) =>
      invoke<void>("update_network_config", { netConfig }),
    testConnectivity: (targetUrl) =>
      invoke<number>("test_connectivity", { targetUrl }),
    testLlmConnectivity: (profile) =>
      invoke<LlmConnectivityResult>("test_llm_connectivity", { profile }),
    updateAnnotatorConfig: (annotatorConfig) =>
      invoke<void>("update_annotator_config", { annotatorConfig }),
    saveLlmProfiles: (profiles, defaultProfileId) =>
      invoke<void>("save_llm_profiles", { profiles, defaultProfileId }),
    saveLyricsProviders: (providers) =>
      invoke<void>("save_lyrics_providers", { providers }),
    testLyricsProvider: (provider) =>
      invoke<LyricsProviderTestResult>("test_lyrics_provider", { provider }),
    saveActiveTranslator: (translator, targetLang) =>
      invoke<void>("save_active_translator", { translator, targetLang }),

    updateUiSettings: (settings) =>
      invoke<void>("update_ui_settings", { settings }),
    setOverlayLocked: (locked) =>
      invoke<void>("set_overlay_locked", { locked }),
    setOverlayVisible: (visible) =>
      invoke<void>("set_overlay_visible", { visible }),
    openMainWindow: (tab) => invoke<void>("open_main_window", { tab }),
    quitApp: () => invoke<void>("quit_app"),
  };
}
