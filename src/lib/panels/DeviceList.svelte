<!-- Pond DeviceList.qml: title (+ optional icon), a header control at the right, a
     scrolling list of rows with an inline footer row, empty text and an error line. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "$lib/ui/Icon.svelte";

  let {
    title,
    titleIcon,
    height = 306,
    listTop = 64,
    emptyText = "",
    message = "",
    empty = false,
    header,
    rows,
    footer,
    onback,
  }: {
    title: string;
    titleIcon?: string;
    height?: number;
    listTop?: number;
    emptyText?: string;
    message?: string;
    empty?: boolean;
    header?: Snippet;
    rows?: Snippet;
    footer?: Snippet;
    onback?: () => void;
  } = $props();
</script>

<div class="list-panel" style:height="{height + (message ? 44 : 0)}px">
  <div class="title">
    {#if onback}
      <button class="back" aria-label="Back" onclick={onback}>‹</button>
    {/if}
    {#if titleIcon}<Icon src={titleIcon} width={20} height={20} />{/if}
    <span>{title}</span>
  </div>
  {#if header}<div class="header">{@render header()}</div>{/if}
  <div class="scroll" style:top="{listTop}px" style:height="{height - listTop}px">
    {@render rows?.()}
    {#if empty && emptyText}<p class="empty">{emptyText}</p>{/if}
    {@render footer?.()}
  </div>
  {#if message}<p class="message" style:top="{height}px">{message}</p>{/if}
</div>

<style>
  .list-panel {
    position: relative;
    width: 316px;
  }
  .title {
    position: absolute;
    left: 19.5px;
    top: 19.5px;
    height: 28px;
    display: flex;
    align-items: center;
    gap: 4px;
    font: 400 20px/1 var(--font-title);
    color: var(--text);
  }
  .back {
    width: 20px;
    height: 28px;
    margin-left: -6px;
    font: 400 24px/26px var(--font-ui);
    opacity: 0.6;
  }
  .back:hover {
    opacity: 1;
  }
  .header {
    position: absolute;
    left: 241.5px;
    top: 19.5px;
    width: 54px;
    height: 28px;
  }
  .scroll {
    position: absolute;
    left: 8px;
    width: 300px;
    overflow-y: auto;
    scrollbar-width: none;
    mask-image: linear-gradient(transparent, #000 6px, #000 calc(100% - 6px), transparent);
    padding-bottom: 8px;
  }
  .empty {
    margin: 8px 12px;
    font: 400 13px/1.4 var(--font-ui);
    color: var(--text);
    opacity: 0.5;
    white-space: pre-line;
  }
  .message {
    position: absolute;
    left: 20px;
    width: 276px;
    margin: 0;
    font: 400 12px/1.3 var(--font-ui);
    color: var(--error-text);
  }
</style>
