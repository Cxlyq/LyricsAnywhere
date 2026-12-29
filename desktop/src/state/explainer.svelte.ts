/**
 * Svelte 5 Runes state store for on-demand single-line LLM explanations.
 */

import type {
  CoreError,
  CoreEvent,
  LineExplanation,
  LyricLine,
} from "../types/core";

class ExplainerStore {
  activeRequestId = $state<string | null>(null);
  targetLineIndex = $state<number | null>(null);
  targetLineText = $state<string>("");
  lastRequestedLine = $state<LyricLine | null>(null);
  streamingMarkdown = $state<string>("");
  explanation = $state<LineExplanation | null>(null);
  isStreaming = $state<boolean>(false);
  error = $state<CoreError | null>(null);

  startRequest(requestId: string, line: LyricLine): void {
    this.activeRequestId = requestId;
    this.targetLineIndex = line.index;
    this.targetLineText = line.text;
    this.lastRequestedLine = line;
    this.streamingMarkdown = "";
    this.explanation = null;
    this.isStreaming = true;
    this.error = null;
  }

  fail(requestId: string, error: CoreError): void {
    if (this.activeRequestId !== requestId) return;
    this.isStreaming = false;
    this.error = error;
  }

  reset(): void {
    this.activeRequestId = null;
    this.targetLineIndex = null;
    this.targetLineText = "";
    this.lastRequestedLine = null;
    this.streamingMarkdown = "";
    this.explanation = null;
    this.isStreaming = false;
    this.error = null;
  }

  handleCoreEvent(evt: CoreEvent): void {
    if (evt.event === "explainStreamChunk") {
      if (evt.payload.requestId !== this.activeRequestId) return;
      this.streamingMarkdown += evt.payload.deltaText;
      return;
    }

    if (evt.event === "explainCompleted") {
      if (evt.payload.requestId !== this.activeRequestId) return;
      this.explanation = evt.payload;
      this.streamingMarkdown = evt.payload.rawMarkdown;
      this.isStreaming = false;
      this.error = null;
    }
  }
}

export const explainerStore = new ExplainerStore();
