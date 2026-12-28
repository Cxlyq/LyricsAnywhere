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
  class={["ruby-line-wrap", { "is-active": isActive, "is-clickable": Boolean(onSelect) }]}
  style:font-family={uiSettings.fontFamily}
>
  <button
    type="button"
    class="lyric-button"
    disabled={!onSelect}
    onclick={() => onSelect?.(line)}
    style:font-size="{fontSize}px"
    style:color={isActive ? uiSettings.activeTextColor : uiSettings.inactiveTextColor}
    style:-webkit-text-stroke="{uiSettings.strokeWidthPx}px {uiSettings.strokeColor}"
    style:paint-order="stroke fill"
  >
    {#if uiSettings.showFurigana && annotated && annotated.segments.length > 0}
      {#each annotated.segments as seg, i (`${line.index}-${i}`)}
        {#if seg.isKanji && seg.furigana}
          <ruby>
            {seg.surface}<rt style:font-size="{rtSize}px">{seg.furigana}</rt>
          </ruby>
        {:else}
          <span>{seg.surface}</span>
        {/if}
      {/each}
    {:else}
      <span>{line.text}</span>
    {/if}
  </button>

  {#if uiSettings.showRomaji && annotated?.fullRomaji}
    <p class="romaji-line">{annotated.fullRomaji}</p>
  {/if}

  {#if uiSettings.showTranslation && displayTranslation}
    <p class="translation-line">{displayTranslation}</p>
  {/if}
</div>

<style>
  .ruby-line-wrap {
    max-width: 100%;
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
</style>
