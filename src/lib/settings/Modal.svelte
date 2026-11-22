<!-- Pond settings/Modal.qml: a centred 580 px page (radius 32) with a serif title, a
     scrolling body and Pond's floating back button on the top-right corner. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { theme } from "$lib/services";
  import { themeTokens } from "$lib/theme/apply.svelte";
  import closeIcon from "../../assets/pond/wifi/close.svg";
  import Icon from "$lib/ui/Icon.svelte";

  let { title, maxHeight, width = 580, onback, children }: { title: string; maxHeight: number; width?: number; onback: () => void; children: Snippet } = $props();

  const gradient = $derived.by(() => {
    const g = themeTokens.value["modal-gradient"];
    return g && g !== "none" ? String(g) : null;
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="modal"
  class:translucent={theme.value?.translucent}
  style:background={gradient ?? "var(--modal-surface)"}
  style:max-height="{maxHeight}px"
  style:width="{width}px"
  onclick={(e) => e.stopPropagation()}
>
  <h1>{title}</h1>
  <div class="body">
    {@render children()}
  </div>
  <button class="back" aria-label="Back to settings" title="Back to settings" onclick={onback}>
    <Icon src={closeIcon} width={20} height={20} />
  </button>
</div>

<style>
  .modal {
    position: relative;
    max-width: calc(100vw - 60px);
    border-radius: calc(var(--panel-radius, 8px) * 4);
    display: flex;
    flex-direction: column;
    color: var(--text);
  }
  .modal.translucent::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 1px var(--modal-border);
    pointer-events: none;
  }
  h1 {
    margin: 0;
    padding: 20px 30px 0;
    height: 82px;
    flex: none;
    font: 400 32px/42px var(--font-title);
    letter-spacing: -0.64px;
  }
  .body {
    overflow-y: auto;
    scrollbar-width: none;
    padding-bottom: 30px;
    border-radius: 0 0 calc(var(--panel-radius, 8px) * 4) calc(var(--panel-radius, 8px) * 4);
  }
  .back {
    position: absolute;
    right: -20px;
    top: -13px;
    width: 40px;
    height: 40px;
    border-radius: 12px;
    display: grid;
    place-items: center;
    background: var(--close-fill);
    box-shadow: inset 0 0 0 1px var(--close-border);
    color: var(--close-glyph);
    z-index: 2;
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .back:hover {
    background: var(--close-hover);
    box-shadow: inset 0 0 0 1px var(--close-hover-border);
    color: var(--close-hover-glyph);
  }
</style>
