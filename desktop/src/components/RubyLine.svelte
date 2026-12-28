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
  let fontSize = $derived(isActive ? uiSettings.fontSizePx : Math.round(uiSettings.fontSizePx * 0.78));
  let rtSize = $derived(Math.max(10, Math.round(fontSize * uiSettings.furiganaScale)));
</script>

<div
  class={["ruby-line-wrap", { "is-active": isActive }]}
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
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 0.15rem;
    transition: opacity 160ms ease, transform 160ms ease;
    opacity: 0.82;
  }

  .ruby-line-wrap.is-active {
    opacity: 1;
  }

  .lyric-button {
    all: unset;
    cursor: pointer;
    font-weight: 700;
    line-height: 1.55;
    text-shadow: 0 2px 8px rgba(0, 0, 0, 0.78);
    display: inline-flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: flex-end;
  }

  .lyric-button:disabled {
    cursor: default;
  }

  .romaji-line {
    margin: 0;
    font-size: 0.85rem;
    color: rgba(226, 232, 240, 0.92);
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.85);
    letter-spacing: 0.02em;
  }

  .translation-line {
    margin: 0;
    font-size: 0.98rem;
    font-weight: 500;
    color: rgba(248, 250, 252, 0.96);
    text-shadow: 0 1px 6px rgba(0, 0, 0, 0.9);
  }
</style>
