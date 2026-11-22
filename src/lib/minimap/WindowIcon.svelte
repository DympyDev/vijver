<!-- Pond minimap/WindowIcon.qml: one window as an outlined circle with its app icon. -->
<script lang="ts">
  import { appIcon } from "$lib/icons.svelte";
  import { theme, type WmWindow } from "$lib/services";

  let { win, size = 40, onactivate }: { win: WmWindow; size?: number; onactivate?: (hwnd: number) => void } = $props();

  const icon = $derived(appIcon(win.iconKey));
  const translucent = $derived(theme.value?.translucent ?? true);
</script>

<button
  class="win"
  class:translucent
  style:width="{size}px"
  style:height="{size}px"
  title={win.title ? `${win.title} · ${win.app}` : win.app}
  aria-label={win.title || win.app}
  onclick={(e) => {
    e.stopPropagation();
    onactivate?.(win.hwnd);
  }}
>
  {#if icon}
    <img src={icon.url} alt="" draggable="false" />
  {:else}
    <span class="letter">{(win.app[0] ?? "?").toUpperCase()}</span>
  {/if}
</button>

<style>
  .win {
    position: relative;
    display: grid;
    place-items: center;
    border-radius: calc(var(--control-roundness, 1) * 50%);
    box-shadow: inset 0 0 0 1px var(--workspace-icon-outline);
    background: transparent;
    transition:
      background-color var(--hover-duration) var(--hover-easing),
      box-shadow var(--hover-duration) var(--hover-easing);
  }
  .win:hover {
    background: var(--workspace-control-hover);
    box-shadow: none;
  }
  img,
  .letter {
    width: 16px;
    height: 16px;
    opacity: 0.9;
    transition: opacity var(--hover-duration) var(--hover-easing);
  }
  .translucent img,
  .translucent .letter,
  .win:hover img,
  .win:hover .letter {
    opacity: 1;
  }
  .letter {
    display: grid;
    place-items: center;
    font-size: 11px;
    font-weight: 600;
  }
</style>
