<!-- Pond notifications/Card.qml. Three uses:
     - inline: the preview inside the expanded sidebar card (no icon, relative time),
     - panelRow: a row in the notification center list (divider, no own surface),
     - default: a standalone card (toast, single-item center).
     The close button sits inside the card's top-right corner (Pond floats it half
     outside, which a rounded DWM window can't show). -->
<script lang="ts">
  import Icon from "$lib/ui/Icon.svelte";
  import { notifications, theme, type NotificationItem } from "$lib/services";
  import { iconFor, message, relativeTime, timeLabel, title } from "./format.svelte";
  import closeIcon from "../../assets/pond/close.svg";

  let {
    item,
    inline = false,
    panelRow = false,
    showDivider = false,
    closeEnabled = true,
    radius = "var(--card-radius, 16px)",
    onactivate,
    ondismiss,
  }: {
    item: NotificationItem;
    inline?: boolean;
    panelRow?: boolean;
    showDivider?: boolean;
    closeEnabled?: boolean;
    /** Pixels, or any CSS length (the default follows the theme's card radius). */
    radius?: number | string;
    onactivate?: () => void;
    ondismiss?: () => void;
  } = $props();

  let hovered = $state(false);
  const translucent = $derived(theme.value?.translucent ?? true);
  const icon = $derived(inline ? null : iconFor(notifications.value, item.aumid));
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<div
  class="card"
  class:inline
  class:row={panelRow}
  class:solid={!inline && !(panelRow && translucent)}
  class:hovered
  style:border-radius={typeof radius === "number" ? `${radius}px` : radius}
  role="button"
  tabindex="-1"
  onpointerenter={() => (hovered = true)}
  onpointerleave={() => (hovered = false)}
  onclick={() => onactivate?.()}
>
  {#if !inline}<span class="hover"></span>{/if}
  <div class="head">
    {#if !inline}
      {#if icon}
        <img class="app" src={icon} alt="" />
      {:else}
        <span class="app placeholder"></span>
      {/if}
    {/if}
    <span class="title">{title(item)}</span>
    <span class="time" class:gone={closeEnabled && hovered}>{inline ? relativeTime(item.time) : timeLabel(item.time)}</span>
  </div>
  <p class="body">{message(item)}</p>
  {#if showDivider}<span class="divider"></span>{/if}
  {#if closeEnabled}
    <button
      class="close"
      class:on={hovered}
      aria-label="Dismiss"
      title="Dismiss"
      onclick={(e) => {
        e.stopPropagation();
        ondismiss?.();
      }}
    >
      <Icon src={closeIcon} width={16} height={16} />
    </button>
  {/if}
</div>

<style>
  .card {
    position: relative;
    width: 100%;
    padding: 16px;
    color: var(--notification-text);
    cursor: pointer;
    text-align: left;
    outline: none;
  }
  .card.solid {
    background: var(--panel-surface);
    box-shadow: inset 0 0 0 1px var(--panel-border);
  }
  .card.inline {
    padding: 12px;
    background: var(--inline-fill);
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .card.inline.hovered {
    background: var(--inline-hover-fill);
  }
  /* Pond: a 4px-inset, radius-10 hover fill. */
  .hover {
    position: absolute;
    inset: 4px;
    border-radius: 10px;
    background: var(--notification-hover);
    opacity: 0;
    transition: opacity var(--hover-duration) var(--hover-easing);
    pointer-events: none;
  }
  .hovered .hover {
    opacity: 1;
  }
  .head {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 16px;
    font-size: 13px;
  }
  .inline .head {
    height: 14px;
    margin-top: 2px;
  }
  .app {
    width: 16px;
    height: 16px;
    flex: none;
    object-fit: contain;
  }
  .placeholder {
    border-radius: 4px;
    background: var(--workspace-placeholder-color);
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    opacity: 0.5;
  }
  .time {
    flex: none;
    margin-left: 4px;
    opacity: 0.5;
    transition: opacity var(--hover-duration) var(--hover-easing);
  }
  .time.gone {
    opacity: 0;
  }
  .body {
    position: relative;
    margin: 12px 0 0;
    font-weight: 500;
    font-size: 13px;
    line-height: 16px;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }
  .inline .body {
    margin-top: 10px;
    line-height: 19px;
  }
  .divider {
    position: absolute;
    left: 16px;
    right: 16px;
    bottom: 0;
    height: 1px;
    background: color-mix(in srgb, var(--panel-text) 10%, transparent);
  }
  .close {
    position: absolute;
    top: 12px;
    right: 12px;
    width: 24px;
    height: 24px;
    border-radius: 4px;
    display: grid;
    place-items: center;
    background: var(--notification-close-fill);
    color: var(--dismiss-glyph);
    opacity: 0;
    pointer-events: none;
    transition:
      opacity var(--hover-duration) var(--hover-easing),
      background-color var(--hover-duration) var(--hover-easing);
  }
  .inline .close {
    top: 8px;
    right: 8px;
    width: 20px;
    height: 20px;
  }
  .close.on {
    opacity: 1;
    pointer-events: auto;
  }
  .close:hover {
    background: var(--notification-close-hover);
    color: var(--dismiss-hover-glyph);
  }
</style>
