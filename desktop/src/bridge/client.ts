/**
 * Unified desktop bridge interface abstracting Tauri v2 IPC and the standalone browser mock.
 */

import type {
  AnnotationResult,
  AnnotatorConfig,
  AssetDescriptor,
  CacheScope,
  CoreEvent,
  ExplainLineRequest,
  LineCorrectionRequest,
  LineExplanation,
  LlmConnectivityResult,
  LlmProfile,
  LyricDocument,
  LyricsPreviewResult,
  LyricsProviderConfig,
  LyricsProviderTestResult,
  LyricsSearchCandidate,
  ManualLyricsSummary,
  ManualSearchQuery,
  NetConfig,
  StorageStats,
  TrackIdentity,
  TranslatorConfig,
} from "../types/core";
import type {
  CoreSettingsView,
  DesktopBootstrapState,
  DesktopEvent,
  DesktopUiSettings,
} from "../types/desktop";
import { createMockBridge } from "./mockBridge";
import { createTauriBridge } from "./tauriBridge";

export type UnsubscribeFn = () => void;

export interface MockPlaybackControls {
  togglePlayPause(): void;
  nextTrack(): void;
  simulateRapidSkip(): void;
  seekToMs(positionMs: number): void;
}

export interface DesktopBridge {
  readonly isMock: boolean;
  readonly mockControls?: MockPlaybackControls;

  onCoreEvent(handler: (event: CoreEvent) => void): Promise<UnsubscribeFn>;
  onDesktopEvent(handler: (event: DesktopEvent) => void): Promise<UnsubscribeFn>;

  getBootstrapState(): Promise<DesktopBootstrapState>;
  getCustomOverlayCss(): Promise<string | null>;
  adjustOffset(deltaMs: number): Promise<number>;
  setOffset(offsetMs: number): Promise<number>;

  refetchLyrics(forceRefresh: boolean): Promise<LyricDocument>;
  searchLyricsManual(query: ManualSearchQuery): Promise<LyricsSearchCandidate[]>;
  selectLyricsCandidate(
    track: TrackIdentity,
    providerId: string,
    candidateId: string,
  ): Promise<LyricDocument>;
  importManualLyrics(track: TrackIdentity, rawLrc: string): Promise<LyricDocument>;
  previewManualLyrics(rawLrc: string): Promise<LyricsPreviewResult>;
  listManualLyrics(): Promise<ManualLyricsSummary[]>;
  deleteManualLyrics(trackFingerprint: string): Promise<void>;
  applyLineCorrection(request: LineCorrectionRequest): Promise<LyricDocument>;
  resetLineOverrides(lyricDocId: string, lineIndex: number): Promise<void>;
  listUserOverrideLines(lyricDocId: string): Promise<number[]>;

  explainLine(request: ExplainLineRequest): Promise<LineExplanation>;
  cancelExplain(requestId: string): Promise<void>;
  refineJapaneseAnnotations(lyricDocId: string): Promise<AnnotationResult>;

  listAssets(): Promise<AssetDescriptor[]>;
  downloadAsset(assetId: string): Promise<void>;
  cancelAssetDownload(assetId: string): Promise<boolean>;
  importLocalAsset(assetId: string, srcPath: string): Promise<void>;
  loadAsset(assetId: string): Promise<void>;
  unloadAsset(assetId: string): Promise<void>;
  uninstallAsset(assetId: string): Promise<void>;

  getStorageStats(): Promise<StorageStats>;
  clearCache(scope: CacheScope): Promise<void>;

  getCoreSettingsView(): Promise<CoreSettingsView>;
  updateNetworkConfig(netConfig: NetConfig): Promise<void>;
  testConnectivity(targetUrl: string): Promise<number>;
  testLlmConnectivity(profile: LlmProfile): Promise<LlmConnectivityResult>;
  updateAnnotatorConfig(annotatorConfig: AnnotatorConfig): Promise<void>;
  saveLlmProfiles(
    profiles: LlmProfile[],
    defaultProfileId?: string,
  ): Promise<void>;
  saveLyricsProviders(providers: LyricsProviderConfig[]): Promise<void>;
  testLyricsProvider(
    provider: LyricsProviderConfig,
  ): Promise<LyricsProviderTestResult>;
  saveActiveTranslator(
    translator?: TranslatorConfig,
    targetLang?: string,
  ): Promise<void>;

  updateUiSettings(settings: DesktopUiSettings): Promise<void>;
  setOverlayLocked(locked: boolean): Promise<void>;
  setOverlayVisible(visible: boolean): Promise<void>;
  openMainWindow(tab?: string): Promise<void>;
  quitApp(): Promise<void>;
}

function isRunningInsideTauri(): boolean {
  return (
    typeof window !== "undefined" &&
    "__TAURI_INTERNALS__" in window &&
    Boolean((window as unknown as Record<string, unknown>).__TAURI_INTERNALS__)
  );
}

let cachedBridge: DesktopBridge | null = null;

/**
 * Returns the singleton [`DesktopBridge`] instance: real Tauri IPC inside the desktop app,
 * or an interactive mock bridge when developing UI directly in a standard web browser.
 */
export function getDesktopBridge(): DesktopBridge {
  if (!cachedBridge) {
    cachedBridge = isRunningInsideTauri()
      ? createTauriBridge()
      : createMockBridge();
  }
  return cachedBridge;
}
