/**
 * Svelte 5 Runes playback & lyrics state store.
 *
 * Enforces strict dual-key ownership guards (`activeTrackFingerprint` and
 * `activeLyricDocId`) as mandated by `docs/client-bridge-contract.md` §3.1 so
 * late IPC events from cancelled tracks can never corrupt the UI.
 */

import type {
  AnnotatedLine,
  AnnotationResult,
  CoreError,
  CoreEvent,
  LyricDocument,
  LyricLine,
  SyncSnapshot,
  TrackIdentity,
  TranslationResult,
} from "../types/core";
import type { DesktopBootstrapState } from "../types/desktop";

class PlaybackStore {
  activeTrackFingerprint = $state<string | null>(null);
  activeTrack = $state<TrackIdentity | null>(null);
  activeLyricDocId = $state<string | null>(null);
  lyrics = $state<LyricDocument | null>(null);
  annotation = $state<AnnotationResult | null>(null);
  translation = $state<TranslationResult | null>(null);
  syncSnapshot = $state<SyncSnapshot | null>(null);
  isLoadingLyrics = $state<boolean>(false);
  lastError = $state<CoreError | null>(null);

  annotationByLine = $derived.by(() => {
    const map = new Map<number, AnnotatedLine>();
    if (this.annotation?.status === "ready") {
      for (const line of this.annotation.lines) {
        map.set(line.lineIndex, line);
      }
    }
    return map;
  });

  translationByLine = $derived.by(() => {
    const map = new Map<number, string>();
    if (this.translation) {
      for (const line of this.translation.lines) {
        map.set(line.lineIndex, line.text);
      }
    }
    return map;
  });

  activeLine = $derived.by((): LyricLine | null => {
    const idx = this.syncSnapshot?.activeLineIndex;
    if (idx === undefined || !this.lyrics) return null;
    return this.lyrics.lines.find((line) => line.index === idx) ?? null;
  });

  nextLine = $derived.by((): LyricLine | null => {
    const idx = this.syncSnapshot?.nextLineIndex;
    if (idx === undefined || !this.lyrics) return null;
    return this.lyrics.lines.find((line) => line.index === idx) ?? null;
  });

  hydrate(state: DesktopBootstrapState): void {
    this.activeTrackFingerprint = state.activeTrackFingerprint ?? null;
    this.activeTrack = state.activeTrack ?? null;
    this.lyrics = state.lyrics ?? null;
    this.activeLyricDocId = state.lyrics?.id ?? null;
    this.annotation = state.annotation ?? null;
    this.translation = state.translation ?? null;
    this.syncSnapshot = state.syncSnapshot ?? null;
    this.isLoadingLyrics = Boolean(state.activeTrack && !state.lyrics);
    this.lastError = null;
  }

  handleCoreEvent(evt: CoreEvent): void {
    switch (evt.event) {
      case "trackChanged": {
        this.activeTrackFingerprint = evt.payload.trackFingerprint;
        this.activeTrack = evt.payload.track;
        this.activeLyricDocId = null;
        this.lyrics = null;
        this.annotation = null;
        this.translation = null;
        this.isLoadingLyrics = true;
        this.lastError = null;
        break;
      }
      case "lyricsLoaded": {
        if (
          this.activeTrackFingerprint !== null &&
          evt.payload.trackFingerprint !== this.activeTrackFingerprint
        ) {
          return;
        }
        this.activeTrackFingerprint = evt.payload.trackFingerprint;
        this.lyrics = evt.payload;
        this.activeLyricDocId = evt.payload.id;
        this.isLoadingLyrics = false;
        this.lastError = null;
        break;
      }
      case "annotationReady": {
        if (evt.payload.lyricDocId !== this.activeLyricDocId) {
          return;
        }
        this.annotation = evt.payload;
        break;
      }
      case "translationReady": {
        if (evt.payload.lyricDocId !== this.activeLyricDocId) {
          return;
        }
        this.translation = evt.payload;
        break;
      }
      case "syncTick": {
        if (
          this.activeTrackFingerprint !== null &&
          evt.payload.trackFingerprint !== this.activeTrackFingerprint
        ) {
          return;
        }
        this.syncSnapshot = evt.payload;
        break;
      }
      case "errorOccurred": {
        this.lastError = evt.payload;
        if (evt.payload.code === "LYRICS_NOT_FOUND") {
          this.isLoadingLyrics = false;
        }
        break;
      }
      default:
        break;
    }
  }
}

export const playbackStore = new PlaybackStore();
