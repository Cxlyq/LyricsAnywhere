/**
 * Byte-exact TypeScript mirror of `core/lyrics-types` (`CONTRACT_SCHEMA_VERSION = 1`).
 *
 * Every field uses camelCase JSON serialization matching Rust `serde(rename_all = "camelCase")`.
 * See `docs/client-bridge-contract.md` and `docs/core-contract.md`.
 */

export const CONTRACT_SCHEMA_VERSION = 1;

// ============================================================================
// 1. Media & Timeline Sync (`media.rs`)
// ============================================================================

export type PlaybackStatus = "playing" | "paused" | "stopped";

export interface TrackIdentity {
  title: string;
  artist: string;
  album?: string;
  durationMs?: number;
  sourceApp: string;
}

export interface MediaPlaybackInput {
  track?: TrackIdentity;
  status: PlaybackStatus;
  positionMs: number;
  playbackRate: number;
  capturedAtMs: number;
}

export interface SyncSnapshot {
  trackFingerprint: string;
  status: PlaybackStatus;
  currentPositionMs: number;
  activeLineIndex?: number;
  nextLineIndex?: number;
  lineProgress: number;
  appliedOffsetMs: number;
}

// ============================================================================
// 2. Lyrics Document & Search (`lyrics.rs`)
// ============================================================================

export interface WordTiming {
  startMs: number;
  endMs?: number;
  text: string;
}

export interface LyricLine {
  index: number;
  startMs?: number;
  endMs?: number;
  text: string;
  embeddedTranslation?: string;
  words?: WordTiming[];
}

export interface LyricDocument {
  id: string;
  trackFingerprint: string;
  sourceProvider: string;
  isSynced: boolean;
  lines: LyricLine[];
  rawLrc?: string;
  languageHint?: string;
}

export interface ManualSearchQuery {
  keyword: string;
  artist?: string;
}

export interface LyricsSearchCandidate {
  candidateId: string;
  sourceProvider: string;
  title: string;
  artist: string;
  album?: string;
  durationMs?: number;
  isSynced: boolean;
}

export interface ManualLyricsSummary {
  trackFingerprint: string;
  title?: string;
  artist?: string;
  isSynced: boolean;
  lineCount: number;
  updatedAtMs: number;
}

export interface LyricsPreviewResult {
  isSynced: boolean;
  lineCount: number;
  languageHint?: string;
  detectedTitle?: string;
  detectedArtist?: string;
  sampleLines: LyricLine[];
}

export type LyricsProviderKind = "builtInLrclib" | "customHttp";

export interface LyricsProviderConfig {
  id: string;
  displayName: string;
  kind: LyricsProviderKind;
  enabled: boolean;
  priority: number;
  baseUrl?: string;
  authHeaderName?: string;
  apiKey?: string;
  supportsSearch: boolean;
}

export interface LyricsProviderTestResult {
  providerId: string;
  latencyMs: number;
  matched: boolean;
  isSynced: boolean;
  lineCount: number;
  sampleLine?: string;
}

export interface LineCorrectionRequest {
  track: TrackIdentity;
  lyricDocId: string;
  lineIndex: number;
  newText?: string;
  segments?: RubySegment[];
  customRomaji?: string;
  translation?: string;
}

// ============================================================================
// 3. Japanese Annotation (`ja.rs`)
// ============================================================================

export type RomajiStyle = "hepburn" | "kunrei";
export type AnnotationSource = "offline" | "llmRefined" | "userEdited";
export type AnnotationStatus = "ready" | "dictionaryNotReady" | "notApplicable";

export interface RubySegment {
  surface: string;
  furigana?: string;
  romaji: string;
  isKanji: boolean;
}

export interface AnnotatedLine {
  lineIndex: number;
  segments: RubySegment[];
  fullRomaji: string;
  source: AnnotationSource;
}

export interface LineRubyOverride {
  lineIndex: number;
  segments: RubySegment[];
}

export interface AnnotationResult {
  lyricDocId: string;
  status: AnnotationStatus;
  lines: AnnotatedLine[];
}

// ============================================================================
// 4. Translation & LLM Line Explanation (`ai.rs`)
// ============================================================================

export type TranslatorConfig =
  | {
      provider: "llmBatch";
      llmProfileId: string;
      includeRubyRefinement?: boolean;
    }
  | {
      provider: "azure";
      apiKey: string;
      region: string;
      endpoint?: string;
    }
  | {
      provider: "google";
      apiKey: string;
    }
  | {
      provider: "deepL";
      apiKey: string;
      endpoint?: string;
    }
  | {
      provider: "customHttp";
      providerId: string;
      endpoint: string;
      apiKey?: string;
    };

export interface TranslatedLine {
  lineIndex: number;
  text: string;
}

export interface TranslationResult {
  lyricDocId: string;
  providerId: string;
  targetLang: string;
  lines: TranslatedLine[];
  rubyOverrides?: LineRubyOverride[];
}

export type LlmKind = "openAiCompatible" | "geminiNative" | "anthropic";

export interface LlmProfile {
  id: string;
  displayName: string;
  kind: LlmKind;
  baseUrl: string;
  apiKey: string;
  model: string;
  temperature: number;
  maxTokens?: number;
}

export interface ExplainLineRequest {
  requestId: string;
  lyricDocId: string;
  track: TrackIdentity;
  targetLineIndex: number;
  targetLine: string;
  prevLines: string[];
  nextLines: string[];
  targetLang: string;
  llmProfileId?: string;
  stream?: boolean;
}

export interface VocabItem {
  surface: string;
  baseForm: string;
  reading: string;
  partOfSpeech: string;
  meaning: string;
}

export interface GrammarPoint {
  pattern: string;
  explanation: string;
  jlptLevel?: string;
}

export interface LineExplanation {
  requestId: string;
  lyricDocId: string;
  targetLineIndex: number;
  literalTranslation: string;
  idiomaticTranslation: string;
  vocabulary: VocabItem[];
  grammarPoints: GrammarPoint[];
  culturalNote?: string;
  rawMarkdown: string;
}

export interface LlmConnectivityResult {
  latencyMs: number;
  model: string;
  replyPreview: string;
}

// ============================================================================
// 5. Config, Assets & Errors (`config.rs`, `asset.rs`, `error.rs`)
// ============================================================================

export type ProxyScheme = "http" | "https" | "socks5";

export type ProxyConfig =
  | { mode: "direct" }
  | { mode: "system" }
  | {
      mode: "custom";
      scheme: ProxyScheme;
      host: string;
      port: number;
      username?: string;
      password?: string;
    };

export interface NetConfig {
  proxy: ProxyConfig;
  connectTimeoutMs: number;
  requestTimeoutMs: number;
  maxRetries: number;
  userAgent: string;
}

export interface AnnotatorConfig {
  romajiStyle: RomajiStyle;
  autoLoadOnJapaneseTrack: boolean;
  enableLlmRefinement: boolean;
  preferredDictionaryId?: string;
  idleUnloadSecs: number;
}

export type CacheScope =
  | "all"
  | "lyrics"
  | "annotations"
  | "translations"
  | "explanations";

export interface StorageStats {
  cacheBytes: number;
  userdataBytes: number;
  assetsBytes: number;
}

export type AssetKind = "japaneseDictionary";

export type AssetState =
  | { status: "notInstalled" }
  | { status: "downloading"; downloadedBytes: number; totalBytes?: number }
  | { status: "verifying" }
  | { status: "installed"; installedBytes: number }
  | { status: "loading" }
  | { status: "loaded"; installedBytes: number }
  | { status: "failed"; reason: string };

export interface AssetDescriptor {
  id: string;
  kind: AssetKind;
  displayName: string;
  description: string;
  version: string;
  expectedBytes: number;
  sha256: string;
  state: AssetState;
}

export type ErrorCode =
  | "INVALID_CONFIG"
  | "STORAGE_ERROR"
  | "NETWORK_ERROR"
  | "PROXY_ERROR"
  | "PROVIDER_ERROR"
  | "RATE_LIMITED"
  | "UNAUTHORIZED"
  | "LYRICS_NOT_FOUND"
  | "LYRICS_PARSE_ERROR"
  | "ASSET_ERROR"
  | "DICTIONARY_NOT_READY"
  | "CANCELLED"
  | "INTERNAL_ERROR";

export interface CoreError {
  code: ErrorCode;
  message: string;
  retryable: boolean;
  detail?: string;
}

// ============================================================================
// 6. Core-to-Shell Push Events (`event.rs`)
// ============================================================================

export type CoreEvent =
  | {
      event: "trackChanged";
      payload: { trackFingerprint: string; track: TrackIdentity };
    }
  | { event: "lyricsLoaded"; payload: LyricDocument }
  | { event: "annotationReady"; payload: AnnotationResult }
  | { event: "translationReady"; payload: TranslationResult }
  | { event: "syncTick"; payload: SyncSnapshot }
  | {
      event: "explainStreamChunk";
      payload: { requestId: string; deltaText: string };
    }
  | { event: "explainCompleted"; payload: LineExplanation }
  | {
      event: "assetDownloadProgress";
      payload: {
        assetId: string;
        downloadedBytes: number;
        totalBytes?: number;
        speedBps: number;
      };
    }
  | {
      event: "assetStateChanged";
      payload: { assetId: string; state: AssetState };
    }
  | { event: "errorOccurred"; payload: CoreError };
