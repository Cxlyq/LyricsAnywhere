<script lang="ts">
  import type { DesktopBridge } from "../bridge/client";
  import { i18n } from "../i18n/index.svelte";
  import type {
    CoreError,
    LyricDocument,
    LyricsPreviewResult,
    TrackIdentity,
  } from "../types/core";

  interface Props {
    open: boolean;
    bridge: DesktopBridge;
    activeTrack: TrackIdentity | null;
    onClose: () => void;
    onImported: (doc: LyricDocument, title: string) => void;
    onError: (message: string) => void;
  }

  let { open, bridge, activeTrack, onClose, onImported, onError }: Props = $props();

  let dialogEl = $state<HTMLDialogElement | null>(null);
  let fileInputEl = $state<HTMLInputElement | null>(null);
  let title = $state("");
  let artist = $state("");
  let rawLrc = $state("");
  let preview = $state<LyricsPreviewResult | null>(null);
  let parseError = $state<string | null>(null);
  let isSaving = $state(false);
  let isDragging = $state(false);
  let dragOffset = $state({ x: 0, y: 0 });
  let isDraggingDialog = $state(false);

  let dragStart = { x: 0, y: 0, ox: 0, oy: 0, minX: 0, maxX: 0, minY: 0, maxY: 0 };
  let previewSeq = 0;

  function formatTimestamp(ms: number): string {
    const totalSeconds = Math.floor(ms / 1000);
    const mins = Math.floor(totalSeconds / 60);
    const secs = totalSeconds % 60;
    const centis = Math.floor((ms % 1000) / 10);
    return `[${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}.${String(centis).padStart(2, "0")}]`;
  }

  function fillFromActiveTrack(): void {
    if (!activeTrack) return;
    title = activeTrack.title;
    artist = activeTrack.artist;
  }

  function applyDetectedTags(): void {
    if (!preview) return;
    if (preview.detectedTitle) title = preview.detectedTitle;
    if (preview.detectedArtist) artist = preview.detectedArtist;
  }

  // Open/close native <dialog> via showModal()/close() when `open` prop changes.
  $effect(() => {
    const el = dialogEl;
    if (!el) return;

    if (open && !el.open) {
      title = activeTrack?.title ?? "";
      artist = activeTrack?.artist ?? "";
      rawLrc = "";
      preview = null;
      parseError = null;
      isSaving = false;
      isDragging = false;
      dragOffset = { x: 0, y: 0 };
      isDraggingDialog = false;
      el.showModal();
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

  // Live debounced Core dry-run parse preview whenever rawLrc changes.
  $effect(() => {
    const content = rawLrc;
    if (!open) return;

    const trimmed = content.trim();
    if (!trimmed) {
      preview = null;
      parseError = null;
      return;
    }

    const seq = ++previewSeq;
    const timer = window.setTimeout(() => {
      void bridge
        .previewManualLyrics(content)
        .then((res) => {
          if (seq !== previewSeq) return;
          preview = res;
          parseError = null;
          // Auto-fill title/artist from embedded LRC tags only when fields are currently blank.
          if (!title.trim() && res.detectedTitle) {
            title = res.detectedTitle;
          }
          if (!artist.trim() && res.detectedArtist) {
            artist = res.detectedArtist;
          }
        })
        .catch((err: CoreError) => {
          if (seq !== previewSeq) return;
          preview = null;
          parseError = i18n.tError(err);
        });
    }, 200);

    return () => window.clearTimeout(timer);
  });

  async function loadTextFromFile(file: File): Promise<void> {
    try {
      const text = await file.text();
      rawLrc = text;
    } catch (err) {
      onError(i18n.t("importModal.fileReadError", { error: String(err) }));
    }
  }

  function handleFileChange(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) {
      void loadTextFromFile(file);
    }
    input.value = "";
  }

  function handleDrop(event: DragEvent): void {
    event.preventDefault();
    isDragging = false;
    const file = event.dataTransfer?.files?.[0];
    if (file) {
      void loadTextFromFile(file);
    }
  }

  async function handleSubmit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const cleanTitle = title.trim();
    if (!cleanTitle) {
      parseError = i18n.t("importModal.titleRequired");
      return;
    }
    if (!preview || isSaving) return;

    isSaving = true;
    try {
      const matchesActive =
        activeTrack &&
        activeTrack.title.trim().toLowerCase() === cleanTitle.toLowerCase() &&
        activeTrack.artist.trim().toLowerCase() === artist.trim().toLowerCase();

      const track: TrackIdentity = matchesActive
        ? activeTrack
        : {
            title: cleanTitle,
            artist: artist.trim(),
            sourceApp: "manual",
          };

      const doc = await bridge.importManualLyrics(track, rawLrc);
      onImported(doc, cleanTitle);
      dialogEl?.close();
    } catch (err) {
      onError(i18n.t("banner.manualLyricsImportFailed", { error: i18n.tError(err) }));
    } finally {
      isSaving = false;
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
  class="import-dialog"
  aria-labelledby="import-lyrics-title"
  style:transform={dragOffset.x !== 0 || dragOffset.y !== 0
    ? `translate(${dragOffset.x}px, ${dragOffset.y}px)`
    : undefined}
  onclose={handleNativeClose}
  {...({ closedby: "any" } as Record<string, string>)}
>
  <form class="import-form" onsubmit={handleSubmit}>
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
        <h1 id="import-lyrics-title">{i18n.t("importModal.title")}</h1>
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
      <div
        class={["file-dropzone", { dragging: isDragging }]}
        role="region"
        ondragover={(e) => {
          e.preventDefault();
          isDragging = true;
        }}
        ondragleave={() => (isDragging = false)}
        ondrop={handleDrop}
      >
        <input
          bind:this={fileInputEl}
          type="file"
          accept=".lrc,.txt,text/plain"
          class="visually-hidden"
          onchange={handleFileChange}
        />
        <button
          type="button"
          class="file-btn"
          onclick={() => fileInputEl?.click()}
        >
          {i18n.t("importModal.chooseFile")}
        </button>
        <span class="drop-hint">{i18n.t("importModal.dropHint")}</span>
      </div>

      <div class="meta-quick-row">
        {#if activeTrack}
          <button
            type="button"
            class="chip-btn"
            onclick={fillFromActiveTrack}
          >
            {i18n.t("importModal.useActiveTrack")}
          </button>
        {/if}
        {#if preview?.detectedTitle && preview.detectedTitle !== title.trim()}
          <button
            type="button"
            class="chip-btn accent"
            onclick={applyDetectedTags}
          >
            {i18n.t("importModal.useDetectedTags", { title: preview.detectedTitle })}
          </button>
        {/if}
      </div>

      <div class="meta-grid">
        <label class="field">
          <span class="field-label">{i18n.t("importModal.trackTitle")}</span>
          <!-- svelte-ignore a11y_autofocus -->
          <input
            type="text"
            bind:value={title}
            autofocus
            required
            placeholder={i18n.t("importModal.trackTitlePlaceholder")}
          />
        </label>
        <label class="field">
          <span class="field-label">{i18n.t("importModal.trackArtist")}</span>
          <input
            type="text"
            bind:value={artist}
            placeholder={i18n.t("importModal.trackArtistPlaceholder")}
          />
        </label>
      </div>

      <label class="field">
        <span class="field-label">{i18n.t("importModal.rawLyrics")}</span>
        <textarea
          bind:value={rawLrc}
          rows="7"
          placeholder={i18n.t("importModal.rawLyricsPlaceholder")}
        ></textarea>
      </label>

      <section class="preview-box" aria-live="polite">
        <div class="preview-head">
          <span class="preview-title">{i18n.t("importModal.previewTitle")}</span>
          {#if preview}
            <div class="preview-badges">
              <span class={["tag-pill", { accent: preview.isSynced }]}>
                {preview.isSynced ? i18n.t("common.synced") : i18n.t("common.plain")}
              </span>
              <span class="tag-pill">
                {i18n.t("importModal.previewLines", { count: preview.lineCount })}
              </span>
            </div>
          {/if}
        </div>

        {#if parseError}
          <p class="preview-error">{parseError}</p>
        {:else if preview}
          <ul class="preview-lines">
            {#each preview.sampleLines as line (line.index)}
              <li>
                {#if line.startMs !== undefined}
                  <code class="ts-chip">{formatTimestamp(line.startMs)}</code>
                {/if}
                <span>{line.text}</span>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="preview-muted">{i18n.t("importModal.previewEmpty")}</p>
        {/if}
      </section>
    </div>

    <footer class="dialog-foot">
      <button
        type="button"
        class="btn-secondary"
        onclick={() => dialogEl?.close()}
      >
        {i18n.t("common.cancel")}
      </button>
      <button
        type="submit"
        class="btn-primary"
        disabled={!title.trim() || !preview || isSaving}
      >
        {isSaving ? i18n.t("importModal.savingBtn") : i18n.t("importModal.saveBtn")}
      </button>
    </footer>
  </form>
</dialog>

<style>
  .import-dialog {
    margin: auto;
    padding: 0;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg, 16px);
    background: var(--surface-card);
    color: var(--text-primary);
    box-shadow: var(--shadow-float);
    width: min(620px, calc(100vw - 2rem));
    max-height: min(86dvh, 720px);
    overflow: hidden;
  }

  .import-dialog[open] {
    display: flex;
    flex-direction: column;
  }

  .import-dialog:modal {
    overscroll-behavior: contain;
  }

  .import-dialog::backdrop {
    background: rgba(15, 23, 42, 0.45);
    backdrop-filter: blur(4px);
    -webkit-backdrop-filter: blur(4px);
    overflow: hidden;
    overscroll-behavior: contain;
  }

  .import-form {
    display: flex;
    flex-direction: column;
    min-height: 0;
    max-height: min(86dvh, 720px);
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
    gap: var(--space-3);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .file-dropzone {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    flex-wrap: wrap;
    padding: var(--space-3);
    border-radius: var(--radius-md);
    border: 1px dashed var(--border-strong);
    background: var(--surface-subtle);
    transition: border-color 140ms ease, background-color 140ms ease;
  }

  .file-dropzone.dragging {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .file-btn {
    border: 1px solid var(--border-strong);
    background: var(--surface-card);
    color: var(--text-primary);
    border-radius: var(--radius-sm);
    padding: 0.42rem 0.82rem;
    font-size: 0.82rem;
    font-weight: 600;
    cursor: pointer;
  }

  .file-btn:hover {
    border-color: var(--accent);
  }

  .drop-hint {
    font-size: 0.8rem;
    color: var(--text-secondary);
  }

  .meta-quick-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .chip-btn {
    border: 1px solid var(--border-subtle);
    background: var(--surface-subtle);
    color: var(--text-secondary);
    border-radius: var(--radius-pill, 999px);
    padding: 0.24rem 0.65rem;
    font-size: 0.75rem;
    font-weight: 500;
    cursor: pointer;
  }

  .chip-btn:hover {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .chip-btn.accent {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
  }

  .meta-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-3);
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
    min-height: 132px;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 0.8rem;
    line-height: 1.5;
  }

  .field input:focus,
  .field textarea:focus {
    outline: 2px solid color-mix(in srgb, var(--accent) 45%, transparent);
    border-color: var(--accent);
  }

  .preview-box {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--surface-subtle);
    padding: var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .preview-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .preview-title {
    font-size: 0.76rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-secondary);
  }

  .preview-badges {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .tag-pill {
    display: inline-flex;
    align-items: center;
    padding: 0.12rem 0.5rem;
    border-radius: var(--radius-pill, 999px);
    font-size: 0.72rem;
    font-weight: 600;
    background: var(--surface-card);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }

  .tag-pill.accent {
    background: var(--accent-soft);
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    color: var(--accent);
  }

  .preview-lines {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.8rem;
  }

  .preview-lines li {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }

  .ts-chip {
    font-size: 0.72rem;
    color: var(--accent);
    flex-shrink: 0;
    font-variant-numeric: tabular-nums;
  }

  .preview-muted {
    margin: 0;
    font-size: 0.8rem;
    color: var(--text-secondary);
  }

  .preview-error {
    margin: 0;
    font-size: 0.8rem;
    color: var(--danger);
    font-weight: 500;
  }

  .dialog-foot {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-5);
    border-top: 1px solid var(--border-hairline);
    background: var(--surface-card);
  }

  .btn-primary,
  .btn-secondary {
    border-radius: var(--radius-sm);
    padding: 0.48rem 0.95rem;
    font-size: 0.84rem;
    font-weight: 600;
    cursor: pointer;
  }

  .btn-primary {
    border: 1px solid transparent;
    background: var(--accent);
    color: var(--accent-fg, #ffffff);
  }

  .btn-primary:disabled {
    opacity: 0.48;
    cursor: not-allowed;
  }

  .btn-secondary {
    border: 1px solid var(--border-strong);
    background: var(--surface-subtle);
    color: var(--text-primary);
  }

  @media (max-width: 560px) {
    .meta-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
