/**
 * Svelte 5 Runes state store for on-demand single-line LLM explanations.
 */

import type {
  CoreError,
  CoreEvent,
  LineExplanation,
} from "../types/core";

class ExplainerStore {
  activeRequestId = $state<string | null>(null);
  targetLineText = $state<string>("");
  streamingMarkdown = $state<string>("");
  explanation = $state<LineExplanation | null>(null);
  isStreaming = $state<boolean>(false);
  error = $state<CoreError | null>(null);

  startRequest(requestId: string, targetLineText: string): void {
    this.activeRequestId = requestId;
    this.targetLineText = targetLineText;
    this.streamingMarkdown = "";
    this.explanation = null;
    this.isStreaming = true;
    this.error = null;
  }

  fail(error: CoreError): void {
    this.isStreaming = false;
    this.error = error;
  }

  reset(): void {
    this.activeRequestId = null;
    this.targetLineText = "";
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
