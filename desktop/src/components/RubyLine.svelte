<script lang="ts">
  import type { AnnotatedLine, LyricLine } from "../types/core";
  import type { DesktopUiSettings } from "../types/desktop";

  interface Props {
    line: LyricLine;
    annotated?: AnnotatedLine;
    translation?: string;
    uiSettings: DesktopUiSettings;
    isActive?: boolean;
    onSelect?: (line: LyricLine) => void;
  }

  let {
    line,
    annotated,
    translation,
    uiSettings,
    isActive = false,
    onSelect,
  }: Props = $props();

  let displayTranslation = $derived(translation ?? line.embeddedTranslation);
  let fontSize = $derived(
    isActive ? uiSettings.fontSizePx : Math.max(14, Math.round(uiSettings.fontSizePx * 0.74)),
  );
  let rtSize = $derived(Math.max(10, Math.round(fontSize * uiSettings.furiganaScale)));
</script>

<div
  class={[
    "ruby-line-wrap",
    "la-ruby-line",
    { "is-active": isActive, "is-inactive": !isActive, "is-clickable": Boolean(onSelect) },
  ]}
  style:--la-font-family={uiSettings.fontFamily}
  style:--la-font-size="{fontSize}px"
  style:--la-rt-size="{rtSize}px"
  style:--la-text-color={isActive ? uiSettings.activeTextColor : uiSettings.inactiveTextColor}
  style:--la-stroke-width="{uiSettings.strokeWidthPx}px"
  style:--la-stroke-color={uiSettings.strokeColor}
>
  <button
    type="button"
    class="lyric-button la-lyric-text"
    disabled={!onSelect}
    onclick={() => onSelect?.(line)}
  >
    {#if uiSettings.showFurigana && annotated && annotated.segments.length > 0}
      {#each annotated.segments as seg, i (`${line.index}-${i}`)}
        {#if seg.isKanji && seg.furigana}
          <ruby class="la-ruby">
            {seg.surface}<rt class="la-furigana">{seg.furigana}</rt>
          </ruby>
        {:else}
          <span class="la-segment">{seg.surface}</span>
        {/if}
      {/each}
    {:else}
      <span class="la-segment">{line.text}</span>
    {/if}
  </button>

  {#if uiSettings.showRomaji && annotated?.fullRomaji}
    <p class="romaji-line la-romaji">{annotated.fullRomaji}</p>
  {/if}

  {#if uiSettings.showTranslation && displayTranslation}
    <p class="translation-line la-translation">{displayTranslation}</p>
  {/if}
</div>

<style>
  @layer la-overlay-defaults {
    .ruby-line-wrap {
    max-width: 100%;
    font-family: var(--la-font-family);
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 0.16rem;
    opacity: 0.72;
    transform: translateY(0);
    transition:
      opacity 180ms var(--ease-standard, cubic-bezier(0.2, 0, 0, 1)),
      transform 180ms var(--ease-standard, cubic-bezier(0.2, 0, 0, 1));
  }

  .ruby-line-wrap.is-active {
    opacity: 1;
  }

  .ruby-line-wrap.is-clickable:hover .lyric-button {
    filter: brightness(1.06);
  }

  .lyric-button {
    all: unset;
    max-width: 100%;
    cursor: pointer;
    font-family: inherit;
    font-size: var(--la-font-size, 28px);
    color: var(--la-text-color, #ffffff);
    -webkit-text-stroke: var(--la-stroke-width, 2px) var(--la-stroke-color, rgba(10, 14, 24, 0.92));
    paint-order: stroke fill;
    font-weight: 700;
    line-height: 1.52;
    letter-spacing: 0.01em;
    text-shadow:
      0 2px 10px rgba(0, 0, 0, 0.78),
      0 1px 2px rgba(0, 0, 0, 0.9);
    display: inline-flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: flex-end;
    transition: filter 140ms ease;
  }

  .lyric-button rt {
    font-size: var(--la-rt-size, 13px);
  }

  .lyric-button:disabled {
    cursor: default;
  }

  .romaji-line {
    margin: 0;
    max-width: 100%;
    font-size: clamp(0.75rem, 0.7rem + 0.35cqi, 0.9rem);
    font-weight: 500;
    color: rgba(226, 232, 240, 0.9);
    text-shadow:
      0 1px 6px rgba(0, 0, 0, 0.88),
      0 1px 2px rgba(0, 0, 0, 0.95);
    letter-spacing: 0.025em;
  }

  .translation-line {
    margin: 0;
    max-width: 100%;
    font-size: clamp(0.86rem, 0.8rem + 0.4cqi, 1.02rem);
    font-weight: 500;
    color: rgba(248, 250, 252, 0.96);
    text-shadow:
      0 1px 8px rgba(0, 0, 0, 0.9),
      0 1px 2px rgba(0, 0, 0, 0.95);
  }
  }
</style>
