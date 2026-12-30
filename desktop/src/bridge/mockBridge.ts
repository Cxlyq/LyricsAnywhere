/**
 * Standalone interactive mock implementation of [`DesktopBridge`] for browser-only
 * frontend development without requiring Tauri or Spotify to be running.
 *
 * Simulates 20 Hz timeline sync, play/pause, offset adjustment, 250 ms rapid-skip
 * debouncing, two-phase progressive Ruby refinement (`offline` -> `llmRefined`),
 * and SSE streaming single-line AI explanations.
 */

import {
  CONTRACT_SCHEMA_VERSION,
  type AnnotatedLine,
  type AnnotationResult,
  type AnnotatorConfig,
  type AssetDescriptor,
  type CoreEvent,
  type ExplainLineRequest,
  type LineCorrectionRequest,
  type LineExplanation,
  type LyricDocument,
  type LyricsPreviewResult,
  type LyricsProviderConfig,
  type LyricsProviderTestResult,
  type ManualLyricsSummary,
  type NetConfig,
  type PlaybackStatus,
  type StorageStats,
  type SyncSnapshot,
  type TrackIdentity,
  type TranslationResult,
} from "../types/core";
import {
  DEFAULT_UI_SETTINGS,
  type CoreSettingsView,
  type DesktopBootstrapState,
  type DesktopEvent,
  type DesktopUiSettings,
  type OverlayWindowState,
} from "../types/desktop";
import type { DesktopBridge, UnsubscribeFn } from "./client";

interface MockTrackBundle {
  fingerprint: string;
  track: TrackIdentity;
  lyrics: LyricDocument;
  offlineAnnotation: AnnotationResult;
  refinedAnnotation: AnnotationResult;
  translation: TranslationResult;
}

const MOCK_TRACKS: MockTrackBundle[] = [
  {
    fingerprint: "mock-fp-yoru-ni-kakeru",
    track: {
      title: "夜に駆ける",
      artist: "YOASOBI",
      album: "THE BOOK",
      durationMs: 36_000,
      sourceApp: "spotify",
    },
    lyrics: {
      id: "mock-doc-yoru-1",
      trackFingerprint: "mock-fp-yoru-ni-kakeru",
      sourceProvider: "lrclib",
      isSynced: true,
      languageHint: "ja",
      lines: [
        {
          index: 0,
          startMs: 1_500,
          endMs: 6_500,
          text: "沈むように溶けてゆくように",
        },
        {
          index: 1,
          startMs: 6_500,
          endMs: 12_000,
          text: "二人だけの空が広がる夜に",
        },
        {
          index: 2,
          startMs: 14_500,
          endMs: 20_500,
          text: "さよならだけだった その一言で全てが分かった",
        },
        {
          index: 3,
          startMs: 20_500,
          endMs: 27_500,
          text: "日が沈み出した空と君の姿",
        },
      ],
    },
    offlineAnnotation: {
      lyricDocId: "mock-doc-yoru-1",
      status: "ready",
      lines: [
        {
          lineIndex: 0,
          source: "offline",
          fullRomaji: "shizumu you ni tokete yuku you ni",
          segments: [
            { surface: "沈", furigana: "しず", romaji: "shizu", isKanji: true },
            { surface: "むように", romaji: "mu you ni", isKanji: false },
            { surface: "溶", furigana: "と", romaji: "to", isKanji: true },
            { surface: "けてゆくように", romaji: "kete yuku you ni", isKanji: false },
          ],
        },
        {
          lineIndex: 1,
          source: "offline",
          fullRomaji: "futari dake no sora ga hirogaru yoru ni",
          segments: [
            { surface: "二人", furigana: "ふたり", romaji: "futari", isKanji: true },
            { surface: "だけの", romaji: "dake no", isKanji: false },
            { surface: "空", furigana: "そら", romaji: "sora", isKanji: true },
            { surface: "が", romaji: "ga", isKanji: false },
            { surface: "広", furigana: "ひろ", romaji: "hiro", isKanji: true },
            { surface: "がる", romaji: "garu", isKanji: false },
            { surface: "夜", furigana: "よる", romaji: "yoru", isKanji: true },
            { surface: "に", romaji: "ni", isKanji: false },
          ],
        },
        {
          lineIndex: 2,
          source: "offline",
          fullRomaji: "sayonara dake datta sono hitokoto de subete ga wakatta",
          segments: [
            { surface: "さよならだけだった その", romaji: "sayonara dake datta sono", isKanji: false },
            { surface: "一言", furigana: "ひとこと", romaji: "hitokoto", isKanji: true },
            { surface: "で", romaji: "de", isKanji: false },
            { surface: "全", furigana: "すべ", romaji: "sube", isKanji: true },
            { surface: "てが", romaji: "te ga", isKanji: false },
            { surface: "分", furigana: "わ", romaji: "wa", isKanji: true },
            { surface: "かった", romaji: "katta", isKanji: false },
          ],
        },
        {
          lineIndex: 3,
          source: "offline",
          fullRomaji: "hi ga shizumidashita sora to kimi no sugata",
          segments: [
            { surface: "日", furigana: "ひ", romaji: "hi", isKanji: true },
            { surface: "が", romaji: "ga", isKanji: false },
            { surface: "沈", furigana: "しず", romaji: "shizu", isKanji: true },
            { surface: "み", romaji: "mi", isKanji: false },
            { surface: "出", furigana: "だ", romaji: "da", isKanji: true },
            { surface: "した", romaji: "shita", isKanji: false },
            { surface: "空", furigana: "そら", romaji: "sora", isKanji: true },
            { surface: "と", romaji: "to", isKanji: false },
            { surface: "君", furigana: "きみ", romaji: "kimi", isKanji: true },
            { surface: "の", romaji: "no", isKanji: false },
            { surface: "姿", furigana: "すがた", romaji: "sugata", isKanji: true },
          ],
        },
      ],
    },
    refinedAnnotation: {
      lyricDocId: "mock-doc-yoru-1",
      status: "ready",
      lines: [
        {
          lineIndex: 0,
          source: "offline",
          fullRomaji: "shizumu you ni tokete yuku you ni",
          segments: [
            { surface: "沈", furigana: "しず", romaji: "shizu", isKanji: true },
            { surface: "むように", romaji: "mu you ni", isKanji: false },
            { surface: "溶", furigana: "と", romaji: "to", isKanji: true },
            { surface: "けてゆくように", romaji: "kete yuku you ni", isKanji: false },
          ],
        },
        {
          lineIndex: 1,
          source: "llmRefined",
          fullRomaji: "futari dake no sora ga hirogaru yoru ni",
          segments: [
            { surface: "二人", furigana: "ふたり", romaji: "futari", isKanji: true },
            { surface: "だけの", romaji: "dake no", isKanji: false },
            { surface: "空", furigana: "そら", romaji: "sora", isKanji: true },
            { surface: "が", romaji: "ga", isKanji: false },
            { surface: "広", furigana: "ひろ", romaji: "hiro", isKanji: true },
            { surface: "がる", romaji: "garu", isKanji: false },
            { surface: "夜", furigana: "よる", romaji: "yoru", isKanji: true },
            { surface: "に", romaji: "ni", isKanji: false },
          ],
        },
        {
          lineIndex: 2,
          source: "offline",
          fullRomaji: "sayonara dake datta sono hitokoto de subete ga wakatta",
          segments: [
            { surface: "さよならだけだった その", romaji: "sayonara dake datta sono", isKanji: false },
            { surface: "一言", furigana: "ひとこと", romaji: "hitokoto", isKanji: true },
            { surface: "で", romaji: "de", isKanji: false },
            { surface: "全", furigana: "すべ", romaji: "sube", isKanji: true },
            { surface: "てが", romaji: "te ga", isKanji: false },
            { surface: "分", furigana: "わ", romaji: "wa", isKanji: true },
            { surface: "かった", romaji: "katta", isKanji: false },
          ],
        },
        {
          lineIndex: 3,
          source: "offline",
          fullRomaji: "hi ga shizumidashita sora to kimi no sugata",
          segments: [
            { surface: "日", furigana: "ひ", romaji: "hi", isKanji: true },
            { surface: "が", romaji: "ga", isKanji: false },
            { surface: "沈", furigana: "しず", romaji: "shizu", isKanji: true },
            { surface: "み", romaji: "mi", isKanji: false },
            { surface: "出", furigana: "だ", romaji: "da", isKanji: true },
            { surface: "した", romaji: "shita", isKanji: false },
            { surface: "空", furigana: "そら", romaji: "sora", isKanji: true },
            { surface: "と", romaji: "to", isKanji: false },
            { surface: "君", furigana: "きみ", romaji: "kimi", isKanji: true },
            { surface: "の", romaji: "no", isKanji: false },
            { surface: "姿", furigana: "すがた", romaji: "sugata", isKanji: true },
          ],
        },
      ],
    },
    translation: {
      lyricDocId: "mock-doc-yoru-1",
      providerId: "llm-batch-mock",
      targetLang: "zh-CN",
      lines: [
        { lineIndex: 0, text: "仿佛沉溺其中，又仿佛逐渐融化" },
        { lineIndex: 1, text: "在只属于两人的夜空展开之时" },
        { lineIndex: 2, text: "仅仅一句再见，仅凭那一句话便明白了一切" },
        { lineIndex: 3, text: "夕阳西沉的天空与你的身影" },
      ],
    },
  },
  {
    fingerprint: "mock-fp-lemon",
    track: {
      title: "Lemon",
      artist: "米津玄師",
      album: "STRAY SHEEP",
      durationMs: 30_000,
      sourceApp: "spotify",
    },
    lyrics: {
      id: "mock-doc-lemon-1",
      trackFingerprint: "mock-fp-lemon",
      sourceProvider: "lrclib",
      isSynced: true,
      languageHint: "ja",
      lines: [
        { index: 0, startMs: 1_000, endMs: 6_500, text: "夢ならばどれほどよかったでしょう" },
        { index: 1, startMs: 6_500, endMs: 13_000, text: "未だにあなたのことを夢にみる" },
        { index: 2, startMs: 13_000, endMs: 20_000, text: "忘れた物を取りに帰るように" },
      ],
    },
    offlineAnnotation: {
      lyricDocId: "mock-doc-lemon-1",
      status: "ready",
      lines: [
        {
          lineIndex: 0,
          source: "offline",
          fullRomaji: "yume naraba dorehodo yokatta deshou",
          segments: [
            { surface: "夢", furigana: "ゆめ", romaji: "yume", isKanji: true },
            { surface: "ならばどれほどよかったでしょう", romaji: "naraba dorehodo yokatta deshou", isKanji: false },
          ],
        },
        {
          lineIndex: 1,
          source: "offline",
          fullRomaji: "imada ni anata no koto wo yume ni miru",
          segments: [
            { surface: "未", furigana: "いま", romaji: "ima", isKanji: true },
            { surface: "だにあなたのことを", romaji: "da ni anata no koto wo", isKanji: false },
            { surface: "夢", furigana: "ゆめ", romaji: "yume", isKanji: true },
            { surface: "にみる", romaji: "ni miru", isKanji: false },
          ],
        },
        {
          lineIndex: 2,
          source: "offline",
          fullRomaji: "wasureta mono wo tori ni kaeru you ni",
          segments: [
            { surface: "忘", furigana: "わす", romaji: "wasu", isKanji: true },
            { surface: "れた", romaji: "reta", isKanji: false },
            { surface: "物", furigana: "もの", romaji: "mono", isKanji: true },
            { surface: "を", romaji: "wo", isKanji: false },
            { surface: "取", furigana: "と", romaji: "to", isKanji: true },
            { surface: "りに", romaji: "ri ni", isKanji: false },
            { surface: "帰", furigana: "かえ", romaji: "kae", isKanji: true },
            { surface: "るように", romaji: "ru you ni", isKanji: false },
          ],
        },
      ],
    },
    refinedAnnotation: {
      lyricDocId: "mock-doc-lemon-1",
      status: "ready",
      lines: [] as AnnotatedLine[],
    },
    translation: {
      lyricDocId: "mock-doc-lemon-1",
      providerId: "llm-batch-mock",
      targetLang: "zh-CN",
      lines: [
        { lineIndex: 0, text: "如果这一切都是梦境该有多好" },
        { lineIndex: 1, text: "至今仍会在梦中与你相见" },
        { lineIndex: 2, text: "宛如回去取回遗忘之物一般" },
      ],
    },
  },
];

MOCK_TRACKS[1].refinedAnnotation.lines = MOCK_TRACKS[1].offlineAnnotation.lines;

export function createMockBridge(): DesktopBridge {
  const coreListeners = new Set<(event: CoreEvent) => void>();
  const desktopListeners = new Set<(event: DesktopEvent) => void>();

  let trackIdx = 0;
  let status: PlaybackStatus = "playing";
  let basePositionMs = 2_000;
  let baseCapturedAtMs = Date.now();
  let offsetMs = 0;
  let uiSettings: DesktopUiSettings = { ...DEFAULT_UI_SETTINGS };
  let overlayState: OverlayWindowState = {
    visible: true,
    locked: false,
    alwaysOnTop: true,
  };
  let networkConfig: NetConfig = {
    proxy: { mode: "system" },
    connectTimeoutMs: 10_000,
    requestTimeoutMs: 30_000,
    maxRetries: 2,
    userAgent: "LyricsAnywhere/0.1.0",
  };
  let annotatorConfig: AnnotatorConfig = {
    romajiStyle: "hepburn",
    autoLoadOnJapaneseTrack: true,
    enableLlmRefinement: true,
    preferredDictionaryId: "ja-ipadic-v1",
    idleUnloadSecs: 300,
  };
  let targetLang = "zh-CN";
  let storageStats: StorageStats = {
    cacheBytes: 1_843_200,
    userdataBytes: 65_536,
    assetsBytes: 29_360_128,
  };
  let assets: AssetDescriptor[] = [
    {
      id: "ja-unidic-compact-v1",
      kind: "japaneseDictionary",
      displayName: "UniDic Compact (Vibrato)",
      description: "High-accuracy Japanese morphological dictionary for Kanji Furigana.",
      version: "1.0.0",
      expectedBytes: 29_360_128,
      sha256: "mock-sha256-unidic",
      state: { status: "loaded", installedBytes: 29_360_128 },
    },
  ];

  let activePipelineGen = 0;
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  let cancelledExplains = new Set<string>();
  let manualLyricsStore: ManualLyricsSummary[] = [];
  const mockOverrideLines = new Map<string, Set<number>>();
  let lyricsProviders: LyricsProviderConfig[] = [
    {
      id: "lrclib",
      displayName: "LRCLIB (Built-in)",
      kind: "builtInLrclib",
      enabled: true,
      priority: 0,
      baseUrl: "https://lrclib.net",
      supportsSearch: true,
    },
  ];

  function emitCore(event: CoreEvent): void {
    for (const listener of coreListeners) {
      listener(event);
    }
  }

  function emitDesktop(event: DesktopEvent): void {
    for (const listener of desktopListeners) {
      listener(event);
    }
  }

  function computeEffectivePosMs(): number {
    const now = Date.now();
    const raw =
      status === "playing"
        ? basePositionMs + Math.max(0, now - baseCapturedAtMs)
        : basePositionMs;
    const bundle = MOCK_TRACKS[trackIdx];
    const dur = bundle.track.durationMs ?? 30_000;
    const looped = raw >= dur ? raw % dur : raw;
    return looped + offsetMs;
  }

  function buildSnapshot(): SyncSnapshot {
    const bundle = MOCK_TRACKS[trackIdx];
    const pos = computeEffectivePosMs();
    const lines = bundle.lyrics.lines;
    let activeLineIndex: number | undefined;
    let nextLineIndex: number | undefined = lines[0]?.index;
    let lineProgress = 0;

    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      const start = line.startMs ?? 0;
      const end = line.endMs ?? start + 5_000;
      if (pos < start) {
        nextLineIndex = line.index;
        break;
      }
      if (pos >= start && pos < end) {
        activeLineIndex = line.index;
        nextLineIndex = lines[i + 1]?.index;
        lineProgress = Math.min(1, Math.max(0, (pos - start) / Math.max(1, end - start)));
        break;
      }
      nextLineIndex = lines[i + 1]?.index;
    }

    return {
      trackFingerprint: bundle.fingerprint,
      status,
      currentPositionMs: pos,
      activeLineIndex,
      nextLineIndex,
      lineProgress,
      appliedOffsetMs: offsetMs,
    };
  }

  function commitTrackSwitch(nextIndex: number): void {
    trackIdx = nextIndex % MOCK_TRACKS.length;
    basePositionMs = 1_600;
    baseCapturedAtMs = Date.now();
    offsetMs = 0;
    const gen = ++activePipelineGen;
    const bundle = MOCK_TRACKS[trackIdx];

    emitCore({
      event: "trackChanged",
      payload: { trackFingerprint: bundle.fingerprint, track: bundle.track },
    });
    emitCore({ event: "syncTick", payload: buildSnapshot() });

    setTimeout(() => {
      if (gen !== activePipelineGen) return;
      emitCore({ event: "lyricsLoaded", payload: bundle.lyrics });
      emitCore({ event: "syncTick", payload: buildSnapshot() });
    }, 180);

    setTimeout(() => {
      if (gen !== activePipelineGen) return;
      emitCore({ event: "annotationReady", payload: bundle.offlineAnnotation });
    }, 260);

    setTimeout(() => {
      if (gen !== activePipelineGen) return;
      emitCore({ event: "translationReady", payload: bundle.translation });
      if (annotatorConfig.enableLlmRefinement) {
        emitCore({ event: "annotationReady", payload: bundle.refinedAnnotation });
      }
    }, 800);
  }

  setInterval(() => {
    if (status === "playing" && coreListeners.size > 0) {
      emitCore({ event: "syncTick", payload: buildSnapshot() });
    }
  }, 50);

  return {
    isMock: true,
    mockControls: {
      togglePlayPause() {
        const now = Date.now();
        if (status === "playing") {
          basePositionMs = computeEffectivePosMs() - offsetMs;
          baseCapturedAtMs = now;
          status = "paused";
        } else {
          baseCapturedAtMs = now;
          status = "playing";
        }
        emitCore({ event: "syncTick", payload: buildSnapshot() });
      },
      nextTrack() {
        commitTrackSwitch((trackIdx + 1) % MOCK_TRACKS.length);
      },
      simulateRapidSkip() {
        if (debounceTimer) clearTimeout(debounceTimer);
        const target = (trackIdx + 1) % MOCK_TRACKS.length;
        debounceTimer = setTimeout(() => {
          debounceTimer = null;
          commitTrackSwitch(target);
        }, 250);
      },
      seekToMs(positionMs: number) {
        basePositionMs = Math.max(0, positionMs);
        baseCapturedAtMs = Date.now();
        emitCore({ event: "syncTick", payload: buildSnapshot() });
      },
    },

    async onCoreEvent(handler): Promise<UnsubscribeFn> {
      coreListeners.add(handler);
      return () => coreListeners.delete(handler);
    },

    async onDesktopEvent(handler): Promise<UnsubscribeFn> {
      desktopListeners.add(handler);
      return () => desktopListeners.delete(handler);
    },

    async getBootstrapState(): Promise<DesktopBootstrapState> {
      const bundle = MOCK_TRACKS[trackIdx];
      return {
        schemaVersion: CONTRACT_SCHEMA_VERSION,
        capabilities: {
          platform: "windows",
          supportsClickThrough: true,
          supportsGlobalHotkeys: true,
          supportsSystemTray: true,
        },
        overlay: { ...overlayState },
        uiSettings: { ...uiSettings },
        activeTrackFingerprint: bundle.fingerprint,
        activeTrack: bundle.track,
        lyrics: bundle.lyrics,
        annotation: annotatorConfig.enableLlmRefinement
          ? bundle.refinedAnnotation
          : bundle.offlineAnnotation,
        translation: bundle.translation,
        syncSnapshot: buildSnapshot(),
      };
    },

    async getCustomOverlayCss(): Promise<string | null> {
      return null;
    },

    async adjustOffset(deltaMs: number): Promise<number> {
      offsetMs += deltaMs;
      emitCore({ event: "syncTick", payload: buildSnapshot() });
      return offsetMs;
    },

    async setOffset(nextOffsetMs: number): Promise<number> {
      offsetMs = nextOffsetMs;
      emitCore({ event: "syncTick", payload: buildSnapshot() });
      return offsetMs;
    },

    async refetchLyrics(): Promise<LyricDocument> {
      const bundle = MOCK_TRACKS[trackIdx];
      emitCore({ event: "lyricsLoaded", payload: bundle.lyrics });
      emitCore({ event: "syncTick", payload: buildSnapshot() });
      return bundle.lyrics;
    },

    async searchLyricsManual(query) {
      return MOCK_TRACKS.filter(
        (b) =>
          b.track.title.includes(query.keyword) ||
          b.track.artist.includes(query.keyword) ||
          query.keyword.trim() === "",
      ).map((b) => ({
        candidateId: b.lyrics.id,
        sourceProvider: "lrclib",
        title: b.track.title,
        artist: b.track.artist,
        album: b.track.album,
        durationMs: b.track.durationMs,
        isSynced: true,
      }));
    },

    async selectLyricsCandidate(_track, _providerId, candidateId) {
      const found =
        MOCK_TRACKS.find((b) => b.lyrics.id === candidateId) ?? MOCK_TRACKS[trackIdx];
      emitCore({ event: "lyricsLoaded", payload: found.lyrics });
      emitCore({ event: "annotationReady", payload: found.offlineAnnotation });
      emitCore({ event: "translationReady", payload: found.translation });
      emitCore({ event: "syncTick", payload: buildSnapshot() });
      return found.lyrics;
    },

    async importManualLyrics(track, rawLrc) {
      if (!track.title.trim()) {
        throw {
          code: "INVALID_CONFIG",
          message: "Track title must not be empty",
          retryable: false,
        };
      }
      const preview = await this.previewManualLyrics(rawLrc);
      const bundle = MOCK_TRACKS[trackIdx];
      const matchesActive =
        track.title.trim().toLowerCase() === bundle.track.title.trim().toLowerCase();
      const fp = matchesActive
        ? bundle.fingerprint
        : `mock-manual-${track.title.trim().toLowerCase()}-${track.artist.trim().toLowerCase()}`;
      const lines = rawLrc
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line && !/^\[(ti|ar|al|by|offset):/i.test(line))
        .map((raw, index) => {
          const match = raw.match(/^\[(\d{1,2}):(\d{2})(?:[.:](\d{1,3}))?\](.*)$/);
          if (match) {
            const mins = Number(match[1]);
            const secs = Number(match[2]);
            const frac = match[3] ? Number(match[3].padEnd(3, "0").slice(0, 3)) : 0;
            return { index, startMs: (mins * 60 + secs) * 1000 + frac, text: match[4].trim() };
          }
          return { index, text: raw };
        })
        .filter((l) => l.text.length > 0);
      const doc: LyricDocument = {
        id: `manual-${Date.now()}`,
        trackFingerprint: fp,
        sourceProvider: "manual",
        isSynced: preview.isSynced,
        lines,
        rawLrc,
        languageHint: preview.languageHint,
      };
      manualLyricsStore = [
        {
          trackFingerprint: fp,
          title: track.title.trim(),
          artist: track.artist.trim() || undefined,
          isSynced: doc.isSynced,
          lineCount: doc.lines.length,
          updatedAtMs: Date.now(),
        },
        ...manualLyricsStore.filter((item) => item.trackFingerprint !== fp),
      ];
      if (matchesActive) {
        emitCore({ event: "lyricsLoaded", payload: doc });
      }
      return doc;
    },

    async previewManualLyrics(rawLrc): Promise<LyricsPreviewResult> {
      const trimmed = rawLrc.trim();
      if (!trimmed) {
        throw {
          code: "LYRICS_PARSE_ERROR",
          message: "Lyrics content is empty",
          retryable: false,
        };
      }
      let detectedTitle: string | undefined;
      let detectedArtist: string | undefined;
      let isSynced = false;
      const parsed: { index: number; startMs?: number; text: string }[] = [];
      for (const rawLine of trimmed.split(/\r?\n/)) {
        const line = rawLine.trim();
        if (!line) continue;
        const ti = line.match(/^\[ti:(.+)\]$/i);
        if (ti) {
          detectedTitle ??= ti[1].trim();
          continue;
        }
        const ar = line.match(/^\[ar:(.+)\]$/i);
        if (ar) {
          detectedArtist ??= ar[1].trim();
          continue;
        }
        if (/^\[(al|by|offset|length):/i.test(line)) continue;
        const ts = line.match(/^\[(\d{1,2}):(\d{2})(?:[.:](\d{1,3}))?\](.*)$/);
        if (ts) {
          isSynced = true;
          const mins = Number(ts[1]);
          const secs = Number(ts[2]);
          const frac = ts[3] ? Number(ts[3].padEnd(3, "0").slice(0, 3)) : 0;
          const text = ts[4].trim();
          if (text) {
            parsed.push({ index: parsed.length, startMs: (mins * 60 + secs) * 1000 + frac, text });
          }
        } else {
          parsed.push({ index: parsed.length, text: line });
        }
      }
      if (parsed.length === 0) {
        throw {
          code: "LYRICS_PARSE_ERROR",
          message: "No lyric lines found",
          retryable: false,
        };
      }
      return {
        isSynced,
        lineCount: parsed.length,
        languageHint: /[\u3040-\u30ff]/.test(trimmed) ? "ja" : undefined,
        detectedTitle,
        detectedArtist,
        sampleLines: parsed.slice(0, 5),
      };
    },

    async listManualLyrics(): Promise<ManualLyricsSummary[]> {
      return manualLyricsStore.map((item) => ({ ...item }));
    },

    async deleteManualLyrics(trackFingerprint: string): Promise<void> {
      manualLyricsStore = manualLyricsStore.filter(
        (item) => item.trackFingerprint !== trackFingerprint,
      );
      const bundle = MOCK_TRACKS[trackIdx];
      if (bundle.fingerprint === trackFingerprint) {
        emitCore({ event: "lyricsLoaded", payload: bundle.lyrics });
        emitCore({ event: "annotationReady", payload: bundle.offlineAnnotation });
        emitCore({ event: "translationReady", payload: bundle.translation });
      }
    },

    async applyLineCorrection(request: LineCorrectionRequest): Promise<LyricDocument> {
      const bundle = MOCK_TRACKS[trackIdx];
      let nextDoc = bundle.lyrics;
      if (request.newText && request.newText.trim()) {
        const trimmed = request.newText.trim();
        const existing = nextDoc.lines.find((l) => l.index === request.lineIndex);
        if (existing && existing.text !== trimmed) {
          nextDoc = {
            ...nextDoc,
            sourceProvider: "manual",
            lines: nextDoc.lines.map((l) =>
              l.index === request.lineIndex ? { ...l, text: trimmed } : l,
            ),
          };
          bundle.lyrics = nextDoc;
          emitCore({ event: "lyricsLoaded", payload: nextDoc });
        }
      }
      if (request.segments || request.customRomaji) {
        const updatedLine: AnnotatedLine = {
          lineIndex: request.lineIndex,
          source: "userEdited",
          segments: request.segments ?? [
            {
              surface:
                nextDoc.lines.find((l) => l.index === request.lineIndex)?.text ?? "",
              romaji: request.customRomaji ?? "",
              isKanji: false,
            },
          ],
          fullRomaji:
            request.customRomaji?.trim() ||
            (request.segments ?? [])
              .map((s) => s.furigana || s.surface)
              .join(" "),
        };
        const replaceIn = (ann: AnnotationResult): AnnotationResult => ({
          ...ann,
          status: "ready",
          lines: [
            ...ann.lines.filter((l) => l.lineIndex !== request.lineIndex),
            updatedLine,
          ].sort((a, b) => a.lineIndex - b.lineIndex),
        });
        bundle.offlineAnnotation = replaceIn(bundle.offlineAnnotation);
        bundle.refinedAnnotation = replaceIn(bundle.refinedAnnotation);
        emitCore({
          event: "annotationReady",
          payload: annotatorConfig.enableLlmRefinement
            ? bundle.refinedAnnotation
            : bundle.offlineAnnotation,
        });
      }
      if (request.translation !== undefined) {
        const trimmedTr = request.translation.trim();
        bundle.translation = {
          ...bundle.translation,
          lines: trimmedTr
            ? [
                ...bundle.translation.lines.filter(
                  (l) => l.lineIndex !== request.lineIndex,
                ),
                { lineIndex: request.lineIndex, text: trimmedTr },
              ].sort((a, b) => a.lineIndex - b.lineIndex)
            : bundle.translation.lines.filter(
                (l) => l.lineIndex !== request.lineIndex,
              ),
        };
        emitCore({ event: "translationReady", payload: bundle.translation });
      }
      const set = mockOverrideLines.get(nextDoc.id) ?? new Set<number>();
      set.add(request.lineIndex);
      mockOverrideLines.set(nextDoc.id, set);
      return nextDoc;
    },

    async resetLineOverrides(lyricDocId: string, lineIndex: number): Promise<void> {
      const set = mockOverrideLines.get(lyricDocId);
      set?.delete(lineIndex);
      const bundle = MOCK_TRACKS[trackIdx];
      bundle.offlineAnnotation = {
        ...bundle.offlineAnnotation,
        lines: bundle.offlineAnnotation.lines.map((l) =>
          l.lineIndex === lineIndex ? { ...l, source: "offline" } : l,
        ),
      };
      bundle.refinedAnnotation = {
        ...bundle.refinedAnnotation,
        lines: bundle.refinedAnnotation.lines.map((l) =>
          l.lineIndex === lineIndex ? { ...l, source: "offline" } : l,
        ),
      };
      emitCore({
        event: "annotationReady",
        payload: annotatorConfig.enableLlmRefinement
          ? bundle.refinedAnnotation
          : bundle.offlineAnnotation,
      });
      emitCore({ event: "translationReady", payload: bundle.translation });
    },

    async listUserOverrideLines(lyricDocId: string): Promise<number[]> {
      return Array.from(mockOverrideLines.get(lyricDocId) ?? []).sort(
        (a, b) => a - b,
      );
    },

    async explainLine(request: ExplainLineRequest): Promise<LineExplanation> {
      cancelledExplains.delete(request.requestId);
      const chunks = [
        `### Line Analysis: ${request.targetLine}\n\n`,
        `**Literal**: As if sinking, as if melting away.\n`,
        `**Idiomatic**: Gently drifting down into the quiet night.\n\n`,
        `- **〜ように**: expresses simile ("as if / like").\n`,
        `- **〜てゆく**: indicates gradual progression moving away from the speaker.`,
      ];

      for (const chunk of chunks) {
        await new Promise((r) => setTimeout(r, 120));
        if (cancelledExplains.has(request.requestId)) {
          throw {
            code: "CANCELLED",
            message: "Explanation request cancelled",
            retryable: false,
          };
        }
        emitCore({
          event: "explainStreamChunk",
          payload: { requestId: request.requestId, deltaText: chunk },
        });
      }

      const result: LineExplanation = {
        requestId: request.requestId,
        lyricDocId: request.lyricDocId,
        targetLineIndex: request.targetLineIndex,
        literalTranslation: "As if sinking, as if melting away.",
        idiomaticTranslation: "Softly sinking and dissolving into the night.",
        vocabulary: [
          {
            surface: "沈む",
            baseForm: "沈む",
            reading: "しずむ",
            partOfSpeech: "Verb (Godan)",
            meaning: "to sink; to submerge",
          },
          {
            surface: "溶けてゆく",
            baseForm: "溶ける",
            reading: "とけてゆく",
            partOfSpeech: "Verb + Auxiliary",
            meaning: "to gradually melt away",
          },
        ],
        grammarPoints: [
          {
            pattern: "V + ように",
            explanation: "Simile expression meaning 'as if' or 'like'.",
            jlptLevel: "N4",
          },
          {
            pattern: "Vて + ゆく",
            explanation: "Poetic/literary variant of 〜ていく indicating gradual continuation.",
            jlptLevel: "N3",
          },
        ],
        culturalNote: "Repeated 〜ように clauses create a hypnotic, floating rhythm.",
        rawMarkdown: chunks.join(""),
      };

      emitCore({ event: "explainCompleted", payload: result });
      return result;
    },

    async cancelExplain(requestId: string): Promise<void> {
      cancelledExplains.add(requestId);
    },

    async refineJapaneseAnnotations(): Promise<AnnotationResult> {
      const bundle = MOCK_TRACKS[trackIdx];
      emitCore({ event: "annotationReady", payload: bundle.refinedAnnotation });
      return bundle.refinedAnnotation;
    },

    async listAssets() {
      return assets.map((a) => ({ ...a }));
    },

    async downloadAsset(assetId) {
      const target = assets.find((a) => a.id === assetId);
      if (!target) return;
      target.state = { status: "downloading", downloadedBytes: 0, totalBytes: target.expectedBytes };
      emitCore({ event: "assetStateChanged", payload: { assetId, state: target.state } });
      await new Promise((r) => setTimeout(r, 250));
      target.state = { status: "installed", installedBytes: target.expectedBytes };
      emitCore({ event: "assetStateChanged", payload: { assetId, state: target.state } });
    },

    async cancelAssetDownload() {
      return true;
    },

    async importLocalAsset(assetId) {
      const target = assets.find((a) => a.id === assetId);
      if (!target) return;
      target.state = { status: "installed", installedBytes: target.expectedBytes };
      emitCore({ event: "assetStateChanged", payload: { assetId, state: target.state } });
    },

    async loadAsset(assetId) {
      const target = assets.find((a) => a.id === assetId);
      if (!target) return;
      target.state = { status: "loaded", installedBytes: target.expectedBytes };
      emitCore({ event: "assetStateChanged", payload: { assetId, state: target.state } });
    },

    async unloadAsset(assetId) {
      const target = assets.find((a) => a.id === assetId);
      if (!target) return;
      target.state = { status: "installed", installedBytes: target.expectedBytes };
      emitCore({ event: "assetStateChanged", payload: { assetId, state: target.state } });
    },

    async uninstallAsset(assetId) {
      const target = assets.find((a) => a.id === assetId);
      if (!target) return;
      target.state = { status: "notInstalled" };
      emitCore({ event: "assetStateChanged", payload: { assetId, state: target.state } });
    },

    async getStorageStats() {
      return { ...storageStats };
    },

    async clearCache() {
      storageStats = { ...storageStats, cacheBytes: 0 };
    },

    async getCoreSettingsView(): Promise<CoreSettingsView> {
      return {
        network: { ...networkConfig },
        annotator: { ...annotatorConfig },
        targetLang,
        defaultLlmProfileId: "gemini-flash",
        llmProfiles: [
          {
            id: "gemini-flash",
            displayName: "Gemini Flash (Mock)",
            kind: "geminiNative",
            baseUrl: "https://generativelanguage.googleapis.com",
            model: "gemini-2.5-flash",
            temperature: 0.3,
            maxTokens: 2048,
            hasApiKey: true,
            apiKeyMasked: "AIza****mock",
          },
        ],
        activeTranslator: {
          provider: "llmBatch",
          llmProfileId: "gemini-flash",
          includeRubyRefinement: annotatorConfig.enableLlmRefinement,
        },
        lyricsProviders: lyricsProviders.map((p) => ({
          id: p.id,
          displayName: p.displayName,
          kind: p.kind,
          enabled: p.enabled,
          priority: p.priority,
          baseUrl: p.baseUrl,
          authHeaderName: p.authHeaderName,
          hasApiKey: Boolean(p.apiKey?.trim()),
          apiKeyMasked: p.apiKey?.trim() ? "****mock" : undefined,
          supportsSearch: p.supportsSearch,
        })),
      };
    },

    async updateNetworkConfig(next) {
      networkConfig = { ...next };
    },

    async testConnectivity() {
      await new Promise((r) => setTimeout(r, 150));
      return 84;
    },

    async testLlmConnectivity(profile) {
      await new Promise((r) => setTimeout(r, 220));
      return {
        latencyMs: 218,
        model: profile.model || "gemini-2.5-flash",
        replyPreview: "OK",
      };
    },

    async updateAnnotatorConfig(next) {
      annotatorConfig = { ...next };
      const bundle = MOCK_TRACKS[trackIdx];
      emitCore({
        event: "annotationReady",
        payload: next.enableLlmRefinement
          ? bundle.refinedAnnotation
          : bundle.offlineAnnotation,
      });
    },

    async saveLlmProfiles() {},
    async saveLyricsProviders(nextProviders) {
      lyricsProviders = nextProviders.map((p, idx) => ({
        ...p,
        priority: idx,
      }));
    },
    async testLyricsProvider(provider): Promise<LyricsProviderTestResult> {
      await new Promise((r) => setTimeout(r, 180));
      return {
        providerId: provider.id,
        latencyMs: 92,
        matched: true,
        isSynced: true,
        lineCount: 4,
        sampleLine: "沈むように溶けてゆくように",
      };
    },
    async saveActiveTranslator(_translator, nextLang) {
      if (nextLang) targetLang = nextLang;
    },

    async updateUiSettings(next) {
      uiSettings = { ...next };
      emitDesktop({ event: "uiSettingsChanged", payload: { ...uiSettings } });
    },

    async setOverlayLocked(locked) {
      overlayState = { ...overlayState, locked };
      emitDesktop({ event: "overlayStateChanged", payload: { ...overlayState } });
    },

    async setOverlayVisible(visible) {
      overlayState = { ...overlayState, visible };
      emitDesktop({ event: "overlayStateChanged", payload: { ...overlayState } });
    },

    async openMainWindow(tab) {
      if (typeof window !== "undefined") {
        const suffix = tab ? `#${tab}` : "";
        window.open(`/main.html${suffix}`, "_blank");
      }
    },

    async quitApp() {
      // No-op in standalone browser mock mode.
    },
  };
}
