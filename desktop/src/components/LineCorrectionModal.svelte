<script lang="ts">
  import type { DesktopBridge } from "../bridge/client";
  import { i18n } from "../i18n/index.svelte";
  import type {
    AnnotatedLine,
    LyricDocument,
    LyricLine,
    RubySegment,
    TrackIdentity,
  } from "../types/core";

  export type CorrectionFocusSection = "all" | "text" | "ruby" | "translation";

  interface Props {
    open: boolean;
    focusSection: CorrectionFocusSection;
    bridge: DesktopBridge;
    track: TrackIdentity | null;
    lyricDocId: string;
    line: LyricLine | null;
    annotation?: AnnotatedLine;
    translation: string;
    targetLang: string;
    hasOverrides: boolean;
    onClose: () => void;
    onSaved: (lineIndex: number, updatedDoc: LyricDocument) => void;
    onReset: (lineIndex: number) => void;
    onError: (message: string) => void;
  }

  let {
    open,
    focusSection,
    bridge,
    track,
    lyricDocId,
    line,
    annotation,
    translation,
    targetLang,
    hasOverrides,
    onClose,
    onSaved,
    onReset,
    onError,
  }: Props = $props();

  let dialogEl = $state<HTMLDialogElement | null>(null);
  let textInputEl = $state<HTMLInputElement | null>(null);
  let romajiInputEl = $state<HTMLInputElement | null>(null);
  let translationInputEl = $state<HTMLTextAreaElement | null>(null);
  let firstFuriganaEl = $state<HTMLInputElement | null>(null);

  let draftText = $state("");
  let draftSegments = $state<RubySegment[]>([]);
  let initialSegmentsSignature = $state("");
  let draftCustomRomaji = $state("");
  let initialCustomRomaji = $state("");
  let draftTranslation = $state("");
  let initialTranslation = $state("");
  let isSaving = $state(false);
  let isResetting = $state(false);
  let dragOffset = $state({ x: 0, y: 0 });
  let isDraggingDialog = $state(false);

  let dragStart = { x: 0, y: 0, ox: 0, oy: 0, minX: 0, maxX: 0, minY: 0, maxY: 0 };

  const KANJI_RE = /[\u4e00-\u9fff\u3400-\u4dbf々〆ヶ]/;

  function splitLineIntoFallbackSegments(text: string): RubySegment[] {
    if (!text) return [];
    const out: RubySegment[] = [];
    let current = "";
    let currentIsKanji: boolean | null = null;

    for (const ch of text) {
      const isK = KANJI_RE.test(ch);
      if (currentIsKanji === null || currentIsKanji === isK) {
        current += ch;
        currentIsKanji = isK;
      } else {
        out.push({
          surface: current,
          furigana: undefined,
          romaji: "",
          isKanji: currentIsKanji,
        });
        current = ch;
        currentIsKanji = isK;
      }
    }
    if (current) {
      out.push({
        surface: current,
        furigana: undefined,
        romaji: "",
        isKanji: Boolean(currentIsKanji),
      });
    }
    return out;
  }

  function serializeSegments(segments: RubySegment[]): string {
    return JSON.stringify(
      segments.map((s) => [s.surface, (s.furigana ?? "").trim()]),
    );
  }

  let textChanged = $derived(
    Boolean(line && draftText.trim() !== line.text),
  );
  let kanjiSegmentIndices = $derived(
    draftSegments
      .map((seg, idx) =>
        seg.isKanji || KANJI_RE.test(seg.surface) ? idx : -1,
      )
      .filter((idx) => idx >= 0),
  );
  let segmentsDirty = $derived(
    !textChanged && serializeSegments(draftSegments) !== initialSegmentsSignature,
  );
  let romajiDirty = $derived(
    draftCustomRomaji.trim() !== initialCustomRomaji.trim(),
  );
  let translationDirty = $derived(
    draftTranslation.trim() !== initialTranslation.trim(),
  );
  let hasAnyChange = $derived(
    textChanged || segmentsDirty || romajiDirty || translationDirty,
  );
  let canReset = $derived(
    hasOverrides || annotation?.source === "userEdited",
  );

  // Hydrate form and open/close native <dialog> via showModal()/close().
  $effect(() => {
    const el = dialogEl;
    if (!el) return;

    if (open && line && !el.open) {
      draftText = line.text;
      const baseSegs =
        annotation && annotation.segments.length > 0
          ? annotation.segments.map((seg) => ({ ...seg }))
          : splitLineIntoFallbackSegments(line.text);
      draftSegments = baseSegs;
      initialSegmentsSignature = serializeSegments(baseSegs);

      // Only pre-fill custom romaji when this line was previously user-edited;
      // otherwise leave blank so editing Furigana auto-recomputes Romaji cleanly.
      const presetRomaji =
        annotation?.source === "userEdited" ? annotation.fullRomaji : "";
      draftCustomRomaji = presetRomaji;
      initialCustomRomaji = presetRomaji;

      draftTranslation = translation;
      initialTranslation = translation;
      isSaving = false;
      isResetting = false;
      dragOffset = { x: 0, y: 0 };
      isDraggingDialog = false;

      el.showModal();

      // Move focus to the section requested from the right-click context menu.
      queueMicrotask(() => {
        if (focusSection === "translation") {
          translationInputEl?.focus();
        } else if (focusSection === "ruby") {
          if (firstFuriganaEl) {
            firstFuriganaEl.focus();
          } else {
            romajiInputEl?.focus();
          }
        } else {
          textInputEl?.focus();
        }
      });
    } else if (!open && el.open) {
      el.close();
    }
  });

  // Light-dismiss fallback for engines without native `<dialog closedby="any">` (e.g. WebKitGTK).
  $effect(() => {
    const el = dialogEl;
    if (!el || "closedBy" in HTMLDialogElement.prototype) return;

    let pressedOutside = false;
    const isOutside = (e: PointerEvent) => {
      const r = el.getBoundingClientRect();
      return (
        e.clientX < r.left ||
        e.clientX > r.right ||
        e.clientY < r.top ||
        e.clientY > r.bottom
      );
    };

    const handlePointerDown = (e: PointerEvent) => {
      pressedOutside = !isDraggingDialog && isOutside(e);
    };
    const handlePointerUp = (e: PointerEvent) => {
      if (pressedOutside && !isDraggingDialog && isOutside(e) && el.open) {
        el.close();
      }
      pressedOutside = false;
    };

    el.addEventListener("pointerdown", handlePointerDown);
    el.addEventListener("pointerup", handlePointerUp);
    return () => {
      el.removeEventListener("pointerdown", handlePointerDown);
      el.removeEventListener("pointerup", handlePointerUp);
    };
  });

  function updateSegmentFurigana(index: number, value: string): void {
    draftSegments = draftSegments.map((seg, idx) =>
      idx === index ? { ...seg, furigana: value || undefined } : seg,
    );
  }

  async function handleSubmit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!line || !track || isSaving || isResetting) return;

    const cleanText = draftText.trim();
    if (!cleanText) return;

    if (!hasAnyChange) {
      dialogEl?.close();
      return;
    }

    isSaving = true;
    try {
      const sendRuby = !textChanged && (segmentsDirty || romajiDirty);
      const sendCustomRomaji =
        romajiDirty || (textChanged && draftCustomRomaji.trim().length > 0);

      const updatedDoc = await bridge.applyLineCorrection({
        track,
        lyricDocId,
        lineIndex: line.index,
        newText: textChanged ? cleanText : undefined,
        segments: sendRuby
          ? draftSegments.map((seg) => ({
              surface: seg.surface,
              furigana: seg.furigana?.trim() || undefined,
              romaji: seg.romaji,
              isKanji: seg.isKanji || KANJI_RE.test(seg.surface),
            }))
          : undefined,
        customRomaji: sendCustomRomaji
          ? draftCustomRomaji.trim() || undefined
          : undefined,
        translation: translationDirty ? draftTranslation.trim() : undefined,
      });

      onSaved(line.index, updatedDoc);
      dialogEl?.close();
    } catch (err) {
      onError(
        i18n.t("banner.lineCorrectionFailed", { error: i18n.tError(err) }),
      );
    } finally {
      isSaving = false;
    }
  }

  async function handleResetLine(): Promise<void> {
    if (!line || isSaving || isResetting) return;
    isResetting = true;
    try {
      await bridge.resetLineOverrides(lyricDocId, line.index);
      onReset(line.index);
      dialogEl?.close();
    } catch (err) {
      onError(
        i18n.t("banner.lineCorrectionResetFailed", { error: i18n.tError(err) }),
      );
    } finally {
      isResetting = false;
    }
  }

  function handleDragStart(event: PointerEvent): void {
    if (event.button !== 0 || !dialogEl) return;
    if ((event.target as HTMLElement).closest("button")) return;

    const rect = dialogEl.getBoundingClientRect();
    const baseLeft = rect.left - dragOffset.x;
    const baseTop = rect.top - dragOffset.y;
    const margin = 16;

    dragStart = {
      x: event.clientX,
      y: event.clientY,
      ox: dragOffset.x,
      oy: dragOffset.y,
      minX: margin - baseLeft,
      maxX: window.innerWidth - margin - rect.width - baseLeft,
      minY: margin - baseTop,
      maxY: window.innerHeight - 64 - baseTop,
    };
    isDraggingDialog = true;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function handleDragMove(event: PointerEvent): void {
    if (!isDraggingDialog) return;
    const nextX = dragStart.ox + (event.clientX - dragStart.x);
    const nextY = dragStart.oy + (event.clientY - dragStart.y);
    dragOffset = {
      x: Math.min(Math.max(nextX, Math.min(dragStart.minX, dragStart.maxX)), Math.max(dragStart.minX, dragStart.maxX)),
      y: Math.min(Math.max(nextY, Math.min(dragStart.minY, dragStart.maxY)), Math.max(dragStart.minY, dragStart.maxY)),
    };
  }

  function handleDragEnd(event: PointerEvent): void {
    if (!isDraggingDialog) return;
    isDraggingDialog = false;
    try {
      (event.currentTarget as HTMLElement).releasePointerCapture(event.pointerId);
    } catch {
      // Ignore if capture was already released.
    }
  }

  function handleHeaderDblClick(event: MouseEvent): void {
    if ((event.target as HTMLElement).closest("button")) return;
    dragOffset = { x: 0, y: 0 };
  }

  function handleNativeClose(): void {
    if (dialogEl) {
      dialogEl.returnValue = "";
    }
    onClose();
  }
</script>

<dialog
  bind:this={dialogEl}
  class="correction-dialog"
  aria-labelledby="correction-modal-title"
  style:transform={dragOffset.x !== 0 || dragOffset.y !== 0
    ? `translate(${dragOffset.x}px, ${dragOffset.y}px)`
    : undefined}
  onclose={handleNativeClose}
  {...({ closedby: "any" } as Record<string, string>)}
>
  <form class="correction-form" onsubmit={handleSubmit}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <header
      class={["dialog-head", "draggable-head", { dragging: isDraggingDialog }]}
      onpointerdown={handleDragStart}
      onpointermove={handleDragMove}
      onpointerup={handleDragEnd}
      onpointercancel={handleDragEnd}
      ondblclick={handleHeaderDblClick}
    >
      <div class="dialog-title-group">
        <div class="title-line">
          <h1 id="correction-modal-title">{i18n.t("correctionModal.title")}</h1>
          {#if line}
            <span class="tag-pill accent">
              {i18n.t("correctionModal.lineBadge", { num: line.index + 1 })}
            </span>
          {/if}
        </div>
      </div>
      <button
        type="button"
        class="dialog-close-btn"
        aria-label={i18n.t("common.dismiss")}
        title={i18n.t("common.dismiss")}
        onclick={() => dialogEl?.close()}
      >
        ×
      </button>
    </header>

    <div class="dialog-body la-scroll">
      <!-- 1. Lyric Text -->
      <section class="editor-section">
        <label class="field">
          <span class="field-label">{i18n.t("correctionModal.lyricTextLabel")}</span>
          <input
            bind:this={textInputEl}
            type="text"
            bind:value={draftText}
            required
          />
        </label>
        {#if textChanged}
          <p class="inline-notice">{i18n.t("correctionModal.lyricTextHint")}</p>
        {/if}
      </section>

      <!-- 2. Furigana & Romaji -->
      <section class="editor-section">
        <div class="section-head">
          <span class="field-label">{i18n.t("correctionModal.rubySectionTitle")}</span>
          {#if !textChanged}
            <span class="preview-kicker">{i18n.t("correctionModal.rubyPreviewLabel")}</span>
          {/if}
        </div>

        {#if !textChanged}
          <div class="ruby-preview-card" aria-live="polite">
            <div class="ruby-preview-line">
              {#each draftSegments as seg, idx (idx)}
                {#if seg.furigana?.trim()}
                  <ruby>{seg.surface}<rt>{seg.furigana.trim()}</rt></ruby>
                {:else}
                  <span>{seg.surface}</span>
                {/if}
              {/each}
            </div>
            {#if draftCustomRomaji.trim() || annotation?.fullRomaji}
              <div class="ruby-preview-romaji">
                {draftCustomRomaji.trim() || annotation?.fullRomaji}
              </div>
            {/if}
          </div>

          {#if kanjiSegmentIndices.length > 0}
            <div class="segment-grid">
              {#each kanjiSegmentIndices as segIdx, orderIdx (segIdx)}
                <div class="segment-row">
                  <span class="segment-surface" title={i18n.t("correctionModal.segmentSurface")}>
                    {draftSegments[segIdx].surface}
                  </span>
                  {#if orderIdx === 0}
                    <input
                      bind:this={firstFuriganaEl}
                      type="text"
                      value={draftSegments[segIdx].furigana ?? ""}
                      placeholder={i18n.t("correctionModal.segmentFuriganaPlaceholder")}
                      aria-label={`${draftSegments[segIdx].surface} ${i18n.t("correctionModal.segmentFurigana")}`}
                      oninput={(e) =>
                        updateSegmentFurigana(segIdx, e.currentTarget.value)}
                    />
                  {:else}
                    <input
                      type="text"
                      value={draftSegments[segIdx].furigana ?? ""}
                      placeholder={i18n.t("correctionModal.segmentFuriganaPlaceholder")}
                      aria-label={`${draftSegments[segIdx].surface} ${i18n.t("correctionModal.segmentFurigana")}`}
                      oninput={(e) =>
                        updateSegmentFurigana(segIdx, e.currentTarget.value)}
                    />
                  {/if}
                </div>
              {/each}
            </div>
          {:else}
            <p class="muted-note">{i18n.t("correctionModal.rubyNoKanjiHint")}</p>
          {/if}
        {:else}
          <p class="muted-note">{i18n.t("correctionModal.rubyTextChangedHint")}</p>
        {/if}

        <label class="field">
          <span class="field-label">{i18n.t("correctionModal.customRomajiLabel")}</span>
          <input
            bind:this={romajiInputEl}
            type="text"
            bind:value={draftCustomRomaji}
            placeholder={annotation?.fullRomaji ||
              i18n.t("correctionModal.customRomajiPlaceholder")}
          />
        </label>
      </section>

      <!-- 3. Translation -->
      <section class="editor-section">
        <label class="field">
          <span class="field-label">
            {i18n.t("correctionModal.translationLabel", { lang: targetLang })}
          </span>
          <textarea
            bind:this={translationInputEl}
            bind:value={draftTranslation}
            rows="3"
            placeholder={i18n.t("correctionModal.translationPlaceholder")}
          ></textarea>
        </label>
      </section>
    </div>

    <footer class="dialog-foot">
      <div class="foot-left">
        {#if canReset}
          <button
            type="button"
            class="btn-danger-ghost"
            disabled={isSaving || isResetting}
            onclick={() => void handleResetLine()}
          >
            {i18n.t("correctionModal.resetBtn")}
          </button>
        {/if}
      </div>

      <div class="foot-right">
        <button
          type="button"
          class="btn-secondary"
          disabled={isSaving || isResetting}
          onclick={() => dialogEl?.close()}
        >
          {i18n.t("common.cancel")}
        </button>
        <button
          type="submit"
          class="btn-primary"
          disabled={!draftText.trim() || !hasAnyChange || isSaving || isResetting}
        >
          {isSaving
            ? i18n.t("correctionModal.savingBtn")
            : i18n.t("correctionModal.saveBtn")}
        </button>
      </div>
    </footer>
  </form>
</dialog>

<style>
  .correction-dialog {
    margin: auto;
    padding: 0;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg, 16px);
    background: var(--surface-card);
    color: var(--text-primary);
    box-shadow: var(--shadow-float);
    width: min(600px, calc(100vw - 2rem));
    max-height: min(86dvh, 740px);
    overflow: hidden;
  }

  .correction-dialog[open] {
    display: flex;
    flex-direction: column;
  }

  .correction-dialog:modal {
    overscroll-behavior: contain;
  }

  .correction-dialog::backdrop {
    background: rgba(15, 23, 42, 0.45);
    backdrop-filter: blur(4px);
    -webkit-backdrop-filter: blur(4px);
    overflow: hidden;
    overscroll-behavior: contain;
  }

  .correction-form {
    display: flex;
    flex-direction: column;
    min-height: 0;
    max-height: min(86dvh, 740px);
  }

  .dialog-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-5);
    border-bottom: 1px solid var(--border-hairline);
    background: var(--surface-subtle);
  }

  .draggable-head {
    cursor: grab;
    user-select: none;
    touch-action: none;
  }

  .draggable-head.dragging {
    cursor: grabbing;
  }

  .dialog-title-group {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .title-line {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .dialog-title-group h1 {
    margin: 0;
    font-size: 1rem;
    font-weight: 700;
    color: var(--text-primary);
  }

  .dialog-close-btn {
    border: 0;
    background: transparent;
    color: var(--text-secondary);
    width: 28px;
    height: 28px;
    border-radius: var(--radius-sm);
    font-size: 1.25rem;
    line-height: 1;
    cursor: pointer;
    flex-shrink: 0;
  }

  .dialog-close-btn:hover {
    background: var(--surface-subtle);
    color: var(--text-primary);
  }

  .dialog-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--space-4) var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .editor-section {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .preview-kicker {
    font-size: 0.72rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-tertiary);
  }

  .ruby-preview-card {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--surface-subtle);
    padding: var(--space-3) var(--space-4);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    text-align: center;
  }

  .ruby-preview-line {
    font-size: 1.15rem;
    font-weight: 600;
    line-height: 2.05;
    color: var(--text-primary);
  }

  .ruby-preview-line ruby {
    ruby-position: over;
  }

  .ruby-preview-line rt {
    font-size: 0.56em;
    font-weight: 500;
    color: var(--accent);
    letter-spacing: 0.02em;
  }

  .ruby-preview-romaji {
    font-size: 0.8rem;
    color: var(--text-secondary);
  }

  .segment-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(176px, 1fr));
    gap: var(--space-2);
  }

  .segment-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--surface-subtle);
  }

  .segment-surface {
    font-size: 0.92rem;
    font-weight: 700;
    color: var(--text-primary);
    flex-shrink: 0;
    min-width: 1.6rem;
    text-align: center;
  }

  .segment-row input {
    flex: 1;
    min-width: 0;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-canvas);
    color: var(--text-primary);
    padding: 0.3rem 0.45rem;
    font: inherit;
    font-size: 0.82rem;
  }

  .segment-row input:focus {
    outline: 2px solid color-mix(in srgb, var(--accent) 45%, transparent);
    border-color: var(--accent);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .field-label {
    font-size: 0.78rem;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .field input,
  .field textarea {
    width: 100%;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--surface-canvas);
    color: var(--text-primary);
    padding: 0.5rem 0.68rem;
    font: inherit;
    font-size: 0.85rem;
    box-sizing: border-box;
  }

  .field textarea {
    resize: vertical;
    min-height: 76px;
    line-height: 1.45;
  }

  .field input:focus,
  .field textarea:focus {
    outline: 2px solid color-mix(in srgb, var(--accent) 45%, transparent);
    border-color: var(--accent);
  }

  .inline-notice {
    margin: 0;
    padding: 0.45rem 0.65rem;
    border-radius: var(--radius-sm);
    border: 1px solid color-mix(in srgb, var(--accent) 35%, transparent);
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 0.78rem;
    line-height: 1.4;
  }

  .muted-note {
    margin: 0;
    font-size: 0.79rem;
    color: var(--text-secondary);
    line-height: 1.45;
  }

  .tag-pill {
    display: inline-flex;
    align-items: center;
    padding: 0.12rem 0.5rem;
    border-radius: var(--radius-pill, 999px);
    font-size: 0.72rem;
    font-weight: 600;
    background: var(--surface-subtle);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }

  .tag-pill.accent {
    background: var(--accent-soft);
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    color: var(--accent);
  }

  .dialog-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-5);
    border-top: 1px solid var(--border-hairline);
    background: var(--surface-card);
  }

  .foot-left,
  .foot-right {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .btn-primary,
  .btn-secondary,
  .btn-danger-ghost {
    border-radius: var(--radius-sm);
    padding: 0.48rem 0.92rem;
    font-size: 0.83rem;
    font-weight: 600;
    cursor: pointer;
  }

  .btn-primary {
    border: 1px solid transparent;
    background: var(--accent);
    color: var(--accent-fg, #ffffff);
  }

  .btn-primary:disabled,
  .btn-secondary:disabled,
  .btn-danger-ghost:disabled {
    opacity: 0.48;
    cursor: not-allowed;
  }

  .btn-secondary {
    border: 1px solid var(--border-strong);
    background: var(--surface-subtle);
    color: var(--text-primary);
  }

  .btn-danger-ghost {
    border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent);
    background: transparent;
    color: var(--danger);
  }

  .btn-danger-ghost:hover:not(:disabled) {
    background: color-mix(in srgb, var(--danger) 10%, transparent);
  }
</style>
