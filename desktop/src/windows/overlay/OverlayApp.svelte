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
  let effectiveBgOpacity = $derived(
    hovered && !locked ? Math.max(ui.backgroundOpacity, 0.56) : ui.backgroundOpacity,
  );

  const USER_CUSTOM_STYLE_ID = "la-user-custom-css";

  $effect(() => {
    const css = overlayStore.customOverlayCss;
    let styleEl = document.getElementById(USER_CUSTOM_STYLE_ID) as HTMLStyleElement | null;

    if (css && css.trim().length > 0) {
      if (!styleEl) {
        styleEl = document.createElement("style");
        styleEl.id = USER_CUSTOM_STYLE_ID;
        document.head.appendChild(styleEl);
      }
      styleEl.textContent = css;
    } else if (styleEl) {
      styleEl.remove();
    }

    return () => {
      // Remove only when the component unmounts cleanly; live updates reuse the element.
    };
  });

  function handleLineClick(_line: LyricLine): void {
    if (locked) return;
    void bridge.openMainWindow("lyrics");
  }
</script>

{#if ready && !shouldHide}
  <main
    class={["overlay-shell", "la-overlay", { "is-locked": locked, "is-hovered": hovered && !locked }]}
    data-la-layout={ui.layoutMode}
    data-la-status={status}
    data-la-locked={locked ? "true" : "false"}
    data-la-hovered={hovered && !locked ? "true" : "false"}
    style:--la-bg-opacity={effectiveBgOpacity}
    onmouseenter={() => (hovered = true)}
    onmouseleave={() => (hovered = false)}
  >
    {#if !locked}
      <header
        class={["floating-capsule", "la-capsule", { visible: hovered || !playbackStore.activeLine }]}
        data-tauri-drag-region
      >
        <div class="track-pill la-track-pill" data-tauri-drag-region>
          <span class={["status-dot", "la-status-dot", { playing: status === "playing" }]}></span>
          {#if playbackStore.activeTrack}
            <span class="track-label la-track-label" data-tauri-drag-region>
              {playbackStore.activeTrack.title} — {playbackStore.activeTrack.artist}
            </span>
          {:else}
            <span class="track-label la-track-label" data-tauri-drag-region>
              {i18n.t("overlay.waitingMedia")}
            </span>
          {/if}
        </div>

        <div class="capsule-actions la-capsule-actions">
          <div class="offset-segment la-offset-controls">
            <button
              type="button"
              class="seg-btn"
              title={i18n.t("overlay.earlierTitle")}
              onclick={() => void bridge.adjustOffset(-200)}
            >
              -0.2s
            </button>
            <span class="offset-value">
              {i18n.t("lyrics.offsetMs", { ms: playbackStore.syncSnapshot?.appliedOffsetMs ?? 0 })}
            </span>
            <button
              type="button"
              class="seg-btn"
              title={i18n.t("overlay.laterTitle")}
              onclick={() => void bridge.adjustOffset(200)}
            >
              +0.2s
            </button>
          </div>

          {#if overlayStore.capabilities.supportsClickThrough}
            <button
              type="button"
              class="capsule-btn"
              title={i18n.t("overlay.lockTitle", { hotkey: ui.unlockHotkey })}
              onclick={() => void bridge.setOverlayLocked(true)}
            >
              <svg viewBox="0 0 16 16" width="13" height="13" fill="none" aria-hidden="true">
                <rect
                  x="3.2"
                  y="7"
                  width="9.6"
                  height="6.5"
                  rx="1.8"
                  stroke="currentColor"
                  stroke-width="1.4"
                />
                <path
                  d="M5.5 7V5.2a2.5 2.5 0 0 1 5 0V7"
                  stroke="currentColor"
                  stroke-width="1.4"
                  stroke-linecap="round"
                />
              </svg>
              <span>{i18n.t("overlay.lock")}</span>
            </button>
          {/if}

          <button
            type="button"
            class="capsule-btn accent"
            onclick={() => void bridge.openMainWindow("lyrics")}
          >
            <svg viewBox="0 0 16 16" width="13" height="13" fill="none" aria-hidden="true">
              <circle cx="8" cy="8" r="2.1" stroke="currentColor" stroke-width="1.4" />
              <path
                d="M8 2.2v1.5m0 8.6v1.5M2.2 8h1.5m8.6 0h1.5M3.9 3.9l1.1 1.1m6 6 1.1 1.1m0-8.2-1.1 1.1m-6 6-1.1 1.1"
                stroke="currentColor"
                stroke-width="1.3"
                stroke-linecap="round"
              />
            </svg>
            <span>{i18n.t("overlay.settings")}</span>
          </button>
        </div>
      </header>
    {/if}

    <section class="lyrics-stage la-stage" aria-live="polite" data-tauri-drag-region>
      {#if playbackStore.isLoadingLyrics}
        <p class="placeholder-text la-placeholder">{i18n.t("overlay.searchingLyrics")}</p>
      {:else if playbackStore.activeLine}
        <div class="active-line-slot la-line-active">
          <RubyLine
            line={playbackStore.activeLine}
            annotated={playbackStore.annotationByLine.get(playbackStore.activeLine.index)}
            translation={playbackStore.translationByLine.get(playbackStore.activeLine.index)}
            uiSettings={ui}
            isActive={true}
            onSelect={locked ? undefined : handleLineClick}
          />
        </div>

        <!-- Fine-grained 20 Hz progress bar isolated from RubyLine re-renders -->
        <div class="progress-track la-progress-track" aria-hidden="true">
          <div class="progress-fill la-progress-fill" style:--line-progress="{lineProgressPct}%"></div>
        </div>

        {#if ui.layoutMode === "doubleLine" && playbackStore.nextLine}
          <div class="next-line-slot la-line-next">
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
        <p class="placeholder-text music-note la-placeholder la-music-note">♪ ♪ ♪</p>
        <div class="next-line-slot la-line-next">
          <RubyLine
            line={playbackStore.nextLine}
            annotated={playbackStore.annotationByLine.get(playbackStore.nextLine.index)}
            translation={playbackStore.translationByLine.get(playbackStore.nextLine.index)}
            uiSettings={ui}
            isActive={false}
          />
        </div>
      {:else if playbackStore.lyrics && !playbackStore.lyrics.isSynced}
        <p class="placeholder-text la-placeholder">{i18n.t("overlay.plainLyricsOnly")}</p>
      {:else if playbackStore.lastError}
        <p class="placeholder-text la-placeholder">{i18n.tError(playbackStore.lastError)}</p>
      {:else}
        <p class="placeholder-text la-placeholder">{i18n.t("overlay.ready")}</p>
      {/if}
    </section>

    {#if bridge.isMock && bridge.mockControls}
      <footer class="mock-bar">
        <span>{i18n.t("overlay.mockMode")}</span>
        <button type="button" class="capsule-btn" onclick={() => bridge.mockControls?.togglePlayPause()}>
          {status === "playing" ? i18n.t("overlay.mockPause") : i18n.t("overlay.mockPlay")}
        </button>
        <button type="button" class="capsule-btn" onclick={() => bridge.mockControls?.nextTrack()}>
          {i18n.t("overlay.mockNext")}
        </button>
        <button type="button" class="capsule-btn" onclick={() => bridge.mockControls?.simulateRapidSkip()}>
          {i18n.t("overlay.mockRapidSkip")}
        </button>
      </footer>
    {/if}
  </main>
{/if}

<style>
  @layer la-overlay-defaults {
    .overlay-shell {
    position: relative;
    height: 100dvh;
    width: 100%;
    padding: 0.85rem 1.25rem;
    border-radius: var(--radius-lg, 16px);
    background-color: rgba(11, 14, 20, var(--la-bg-opacity, 0.42));
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 0.45rem;
    container-type: inline-size;
    border: 1px solid transparent;
    transition:
      background-color 200ms var(--ease-standard, cubic-bezier(0.2, 0, 0, 1)),
      border-color 200ms var(--ease-standard, cubic-bezier(0.2, 0, 0, 1));
  }

  .overlay-shell.is-hovered {
    border-color: rgba(255, 255, 255, 0.14);
  }

  .overlay-shell.is-locked {
    pointer-events: none;
  }

  /* Floating frosted control capsule that fades cleanly on hover */
  .floating-capsule {
    position: absolute;
    top: 0.55rem;
    left: 0.75rem;
    right: 0.75rem;
    z-index: 10;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.6rem;
    padding: 0.32rem 0.55rem;
    border-radius: var(--radius-pill, 999px);
    background: rgba(15, 23, 42, 0.76);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    border: 1px solid rgba(255, 255, 255, 0.14);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
    font-size: 0.76rem;
    color: rgba(241, 245, 249, 0.94);
    opacity: 0;
    transform: translateY(-4px);
    pointer-events: none;
    transition:
      opacity 180ms var(--ease-standard, cubic-bezier(0.2, 0, 0, 1)),
      transform 180ms var(--ease-standard, cubic-bezier(0.2, 0, 0, 1));
  }

  .floating-capsule.visible,
  .floating-capsule:focus-within {
    opacity: 1;
    transform: translateY(0);
    pointer-events: auto;
  }

  .track-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
    padding-left: 0.2rem;
    cursor: grab;
  }

  .track-label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-weight: 500;
  }

  .status-dot {
    width: 7px;
    height: 7px;
    border-radius: 999px;
    background: #94a3b8;
    flex-shrink: 0;
  }

  .status-dot.playing {
    background: #4ade80;
    box-shadow: 0 0 8px rgba(74, 222, 128, 0.75);
  }

  .capsule-actions {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    flex-shrink: 0;
  }

  .offset-segment {
    display: inline-flex;
    align-items: center;
    background: rgba(255, 255, 255, 0.08);
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 999px;
    padding: 0.1rem;
  }

  .seg-btn {
    border: 0;
    background: transparent;
    color: #f8fafc;
    border-radius: 999px;
    padding: 0.18rem 0.45rem;
    font-size: 0.72rem;
    font-weight: 600;
    cursor: pointer;
    transition: background-color 140ms ease;
  }

  .seg-btn:hover {
    background: rgba(255, 255, 255, 0.16);
  }

  .offset-value {
    font-variant-numeric: tabular-nums;
    font-size: 0.72rem;
    opacity: 0.85;
    padding: 0 0.25rem;
  }

  .capsule-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: rgba(255, 255, 255, 0.08);
    color: #f8fafc;
    border-radius: 999px;
    padding: 0.22rem 0.58rem;
    font-size: 0.73rem;
    font-weight: 500;
    cursor: pointer;
    transition:
      background-color 140ms ease,
      border-color 140ms ease;
  }

  .capsule-btn:hover {
    background: rgba(255, 255, 255, 0.18);
  }

  .capsule-btn.accent {
    background: color-mix(in srgb, var(--la-accent-dark, #818cf8) 38%, transparent);
    border-color: color-mix(in srgb, var(--la-accent-dark, #818cf8) 58%, transparent);
  }

  .capsule-btn.accent:hover {
    background: color-mix(in srgb, var(--la-accent-dark, #818cf8) 58%, transparent);
  }

  .lyrics-stage {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: center;
    gap: 0.45rem;
    padding-top: 0.35rem;
  }

  .progress-track {
    width: min(440px, 72%);
    height: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.16);
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    width: var(--line-progress, 0%);
    background: linear-gradient(
      90deg,
      var(--la-accent-dark, #818cf8),
      var(--la-accent-gradient-end, #38bdf8)
    );
    border-radius: 999px;
    transition: width 55ms linear;
  }

  .active-line-slot,
  .next-line-slot {
    max-width: 100%;
  }

  .next-line-slot {
    opacity: 0.72;
  }

  .placeholder-text {
    margin: 0;
    color: rgba(226, 232, 240, 0.88);
    font-size: 0.98rem;
    font-weight: 500;
    text-shadow: 0 2px 8px rgba(0, 0, 0, 0.88);
  }

  .music-note {
    letter-spacing: 0.25em;
    opacity: 0.8;
  }

  .mock-bar {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.45rem;
    padding-top: 0.35rem;
    border-top: 1px dashed rgba(255, 255, 255, 0.2);
    font-size: 0.74rem;
    color: #cbd5e1;
  }

  @container (max-width: 520px) {
    .track-label {
      display: none;
    }

    .capsule-btn span {
      display: none;
    }
  }
  }
</style>
