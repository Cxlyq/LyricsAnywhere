<script lang="ts">
  import { getDesktopBridge } from "../../bridge/client";
  import RubyLine from "../../components/RubyLine.svelte";
  import { i18n } from "../../i18n/index.svelte";
  import { overlayStore } from "../../state/overlay.svelte";
  import { playbackStore } from "../../state/playback.svelte";
  import type { LyricLine } from "../../types/core";

  const bridge = getDesktopBridge();

  let hovered = $state(false);
  let ready = $state(false);

  $effect(() => {
    let active = true;
    let unsubCore: (() => void) | null = null;
    let unsubDesktop: (() => void) | null = null;

    void (async () => {
      unsubCore = await bridge.onCoreEvent((evt) => {
        playbackStore.handleCoreEvent(evt);
      });
      unsubDesktop = await bridge.onDesktopEvent((evt) => {
        overlayStore.handleDesktopEvent(evt);
      });
      const bootstrap = await bridge.getBootstrapState();
      if (!active) return;
      overlayStore.hydrate(bootstrap);
      playbackStore.hydrate(bootstrap);
      ready = true;
    })();

    return () => {
      active = false;
      unsubCore?.();
      unsubDesktop?.();
    };
  });

  let ui = $derived(overlayStore.uiSettings);
  let locked = $derived(overlayStore.windowState.locked);
  let status = $derived(playbackStore.syncSnapshot?.status ?? "stopped");
  let lineProgressPct = $derived(
    Math.round((playbackStore.syncSnapshot?.lineProgress ?? 0) * 100),
  );
  let shouldHide = $derived(
    !overlayStore.windowState.visible ||
      (ui.autoHideWhenPaused && status !== "playing"),
  );

  function handleLineClick(_line: LyricLine): void {
    if (locked) return;
    void bridge.openMainWindow("lyrics");
  }
</script>

{#if ready && !shouldHide}
  <main
    class={["overlay-shell", { "is-locked": locked }]}
    style:background-color="rgba(15, 23, 42, {hovered && !locked ? Math.max(ui.backgroundOpacity, 0.62) : ui.backgroundOpacity})"
    onmouseenter={() => (hovered = true)}
    onmouseleave={() => (hovered = false)}
  >
    {#if !locked}
      <header class="overlay-toolbar" data-tauri-drag-region>
        <div class="track-pill" data-tauri-drag-region>
          <span class={["status-dot", { playing: status === "playing" }]}></span>
          {#if playbackStore.activeTrack}
            <span class="track-label">
              {playbackStore.activeTrack.title} — {playbackStore.activeTrack.artist}
            </span>
          {:else}
            <span class="track-label">{i18n.t("overlay.waitingMedia")}</span>
          {/if}
        </div>

        <div class="toolbar-actions">
          <button
            type="button"
            class="tool-btn"
            title={i18n.t("overlay.earlierTitle")}
            onclick={() => void bridge.adjustOffset(-200)}
          >
            -0.2s
          </button>
          <span class="offset-badge">
            {i18n.t("lyrics.offsetMs", { ms: playbackStore.syncSnapshot?.appliedOffsetMs ?? 0 })}
          </span>
          <button
            type="button"
            class="tool-btn"
            title={i18n.t("overlay.laterTitle")}
            onclick={() => void bridge.adjustOffset(200)}
          >
            +0.2s
          </button>
          {#if overlayStore.capabilities.supportsClickThrough}
            <button
              type="button"
              class="tool-btn"
              title={i18n.t("overlay.lockTitle", { hotkey: ui.unlockHotkey })}
              onclick={() => void bridge.setOverlayLocked(true)}
            >
              {i18n.t("overlay.lock")}
            </button>
          {/if}
          <button
            type="button"
            class="tool-btn"
            onclick={() => void bridge.openMainWindow("lyrics")}
          >
            {i18n.t("overlay.settings")}
          </button>
        </div>
      </header>
    {/if}

    <section class="lyrics-stage" aria-live="polite">
      {#if playbackStore.isLoadingLyrics}
        <p class="placeholder-text">{i18n.t("overlay.searchingLyrics")}</p>
      {:else if playbackStore.activeLine}
        <RubyLine
          line={playbackStore.activeLine}
          annotated={playbackStore.annotationByLine.get(playbackStore.activeLine.index)}
          translation={playbackStore.translationByLine.get(playbackStore.activeLine.index)}
          uiSettings={ui}
          isActive={true}
          onSelect={locked ? undefined : handleLineClick}
        />

        <!-- Fine-grained 20 Hz progress bar isolated from RubyLine re-renders -->
        <div class="progress-track" aria-hidden="true">
          <div class="progress-fill" style:--line-progress="{lineProgressPct}%"></div>
        </div>

        {#if ui.layoutMode === "doubleLine" && playbackStore.nextLine}
          <div class="next-line-slot">
            <RubyLine
              line={playbackStore.nextLine}
              annotated={playbackStore.annotationByLine.get(playbackStore.nextLine.index)}
              translation={playbackStore.translationByLine.get(playbackStore.nextLine.index)}
              uiSettings={ui}
              isActive={false}
            />
          </div>
        {/if}
      {:else if playbackStore.nextLine}
        <p class="placeholder-text">♪ ♪ ♪</p>
        <div class="next-line-slot">
          <RubyLine
            line={playbackStore.nextLine}
            annotated={playbackStore.annotationByLine.get(playbackStore.nextLine.index)}
            translation={playbackStore.translationByLine.get(playbackStore.nextLine.index)}
            uiSettings={ui}
            isActive={false}
          />
        </div>
      {:else if playbackStore.lastError}
        <p class="placeholder-text">{i18n.tError(playbackStore.lastError)}</p>
      {:else}
        <p class="placeholder-text">{i18n.t("overlay.ready")}</p>
      {/if}
    </section>

    {#if bridge.isMock && bridge.mockControls}
      <footer class="mock-bar">
        <span>{i18n.t("overlay.mockMode")}</span>
        <button type="button" class="tool-btn" onclick={() => bridge.mockControls?.togglePlayPause()}>
          {status === "playing" ? i18n.t("overlay.mockPause") : i18n.t("overlay.mockPlay")}
        </button>
        <button type="button" class="tool-btn" onclick={() => bridge.mockControls?.nextTrack()}>
          {i18n.t("overlay.mockNext")}
        </button>
        <button type="button" class="tool-btn" onclick={() => bridge.mockControls?.simulateRapidSkip()}>
          {i18n.t("overlay.mockRapidSkip")}
        </button>
      </footer>
    {/if}
  </main>
{/if}

<style>
  .overlay-shell {
    min-height: 100vh;
    width: 100%;
    box-sizing: border-box;
    padding: 0.75rem 1.25rem;
    border-radius: 14px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 0.5rem;
    transition: background-color 180ms ease;
  }

  .overlay-shell.is-locked {
    pointer-events: none;
  }

  .overlay-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    font-size: 0.78rem;
    color: rgba(241, 245, 249, 0.9);
  }

  .track-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }

  .track-label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status-dot {
    width: 8px;
    height: 8px;
    border-radius: 999px;
    background: #94a3b8;
    flex-shrink: 0;
  }

  .status-dot.playing {
    background: #4ade80;
    box-shadow: 0 0 8px rgba(74, 222, 128, 0.7);
  }

  .toolbar-actions {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    flex-shrink: 0;
  }

  .tool-btn {
    border: 1px solid rgba(255, 255, 255, 0.2);
    background: rgba(15, 23, 42, 0.55);
    color: #f8fafc;
    border-radius: 6px;
    padding: 0.2rem 0.5rem;
    font-size: 0.75rem;
    cursor: pointer;
  }

  .tool-btn:hover {
    background: rgba(79, 70, 229, 0.75);
  }

  .offset-badge {
    font-variant-numeric: tabular-nums;
    opacity: 0.85;
    padding: 0 0.25rem;
  }

  .lyrics-stage {
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: center;
    gap: 0.45rem;
  }

  .progress-track {
    width: min(460px, 78%);
    height: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.16);
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    width: var(--line-progress, 0%);
    background: linear-gradient(90deg, #818cf8, #38bdf8);
    transition: width 55ms linear;
  }

  .next-line-slot {
    opacity: 0.72;
  }

  .placeholder-text {
    margin: 0;
    color: rgba(226, 232, 240, 0.85);
    font-size: 1rem;
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.85);
  }

  .mock-bar {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    padding-top: 0.35rem;
    border-top: 1px dashed rgba(255, 255, 255, 0.2);
    font-size: 0.75rem;
    color: #cbd5e1;
  }
</style>
