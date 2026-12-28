<script lang="ts">
  import { i18n } from "../i18n/index.svelte";

  export type ToastTone = "info" | "success" | "error";

  export interface ToastItem {
    id: number;
    message: string;
    tone: ToastTone;
  }

  interface Props {
    items: ToastItem[];
    onDismiss: (id: number) => void;
    onPauseChange?: (paused: boolean) => void;
  }

  let { items, onDismiss, onPauseChange }: Props = $props();
  let hostEl = $state<HTMLDivElement | null>(null);

  // Use native Top-Layer `popover="manual"` when supported so toasts never collide with z-index.
  $effect(() => {
    const el = hostEl;
    if (!el || typeof el.showPopover !== "function") return;
    try {
      if (items.length > 0 && !el.matches(":popover-open")) {
        el.showPopover();
      } else if (items.length === 0 && el.matches(":popover-open")) {
        el.hidePopover();
      }
    } catch {
      // Fallback to fixed positioning when Popover API is unavailable.
    }
  });
</script>

<div
  bind:this={hostEl}
  class={["toast-host", { "has-items": items.length > 0 }]}
  role="region"
  aria-label={i18n.t("toast.regionLabel")}
  aria-live="polite"
  aria-atomic="false"
  popover="manual"
  onmouseenter={() => onPauseChange?.(true)}
  onmouseleave={() => onPauseChange?.(false)}
  onfocusin={() => onPauseChange?.(true)}
  onfocusout={() => onPauseChange?.(false)}
>
  {#each items as item (item.id)}
    <div class={["toast-card", `tone-${item.tone}`]} role="status">
      <span class="toast-dot" aria-hidden="true"></span>
      <span class="toast-message">{item.message}</span>
      <button
        type="button"
        class="toast-close"
        aria-label={i18n.t("common.dismiss")}
        onclick={() => onDismiss(item.id)}
      >
        <svg viewBox="0 0 16 16" width="14" height="14" fill="none" aria-hidden="true">
          <path
            d="M4.5 4.5l7 7m0-7l-7 7"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
          />
        </svg>
      </button>
    </div>
  {/each}
</div>

<style>
  .toast-host {
    position: fixed;
    inset: auto var(--space-5) var(--space-5) auto;
    margin: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    overflow: visible;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: var(--space-2);
    max-width: min(400px, calc(100vw - 32px));
    pointer-events: none;
    z-index: 60;
  }

  .toast-host:not(.has-items) {
    display: none;
  }

  .toast-card {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0.65rem 0.85rem;
    border-radius: var(--radius-md);
    background: var(--surface-elevated);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-float);
    color: var(--text-primary);
    font-size: 0.85rem;
    line-height: 1.4;
    animation: toast-in var(--dur-medium) var(--ease-standard);
    transition:
      opacity var(--dur-medium) var(--ease-standard),
      transform var(--dur-medium) var(--ease-standard);
    transition-behavior: allow-discrete;
  }

  .toast-dot {
    width: 8px;
    height: 8px;
    border-radius: var(--radius-pill);
    flex-shrink: 0;
    background: var(--accent);
  }

  .toast-card.tone-success .toast-dot {
    background: var(--success);
  }

  .toast-card.tone-error {
    border-color: color-mix(in srgb, var(--danger) 42%, var(--border-strong));
  }

  .toast-card.tone-error .toast-dot {
    background: var(--danger);
  }

  .toast-message {
    word-break: break-word;
  }

  .toast-close {
    border: 0;
    background: transparent;
    color: var(--text-tertiary);
    width: 24px;
    height: 24px;
    border-radius: var(--radius-sm);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition:
      background-color var(--dur-fast) var(--ease-standard),
      color var(--dur-fast) var(--ease-standard);
  }

  .toast-close:hover {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  @keyframes toast-in {
    from {
      opacity: 0;
      transform: translateY(10px) scale(0.98);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }
</style>
