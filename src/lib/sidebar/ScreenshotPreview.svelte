<!-- Port of Pond's screenshot/Preview.qml: the newest screenshot above the bottom
     controls for 30 s (156 x 112, 48 x 48 collapsed). Hover shows dismiss and copy;
     clicking the picture opens it (Pond drags it out instead). Collapsed, a click
     copies. "Copy'd" shows while it's freshly on the clipboard. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { screenshot } from "$lib/services";
  import { useSidebar } from "$lib/sidebar/context.svelte";
  import closeIcon from "../../assets/pond/screenshot/close.svg";
  import copyIcon from "../../assets/pond/screenshot/copy.svg";

  let { progress }: { progress: number } = $props();
  const ctx = useSidebar();

  const s = $derived(screenshot.value);
  const shown = $derived(!!s?.path && s.monitor === ctx.label);
  const collapsed = $derived(progress > 0.5);

  let thumb = $state<string | null>(null);
  $effect(() => {
    const path = s?.path;
    thumb = null;
    if (path) call<string | null>("app_icon", { key: `thumb:${path}` }).then((u) => s?.path === path && (thumb = u));
  });

  let hovered = $state(false);
  const copy = () => call("screenshot_copy").catch(console.warn);
</script>

{#if shown}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="preview"
    data-region
    style:width="{collapsed ? 48 : 156}px"
    style:height="{collapsed ? 48 : 112}px"
    onpointerenter={() => (hovered = true)}
    onpointerleave={() => (hovered = false)}
  >
    <button
      class="image"
      aria-label={collapsed ? "Copy screenshot" : "Open screenshot"}
      onclick={() => (collapsed ? copy() : call("screenshot_open").catch(console.warn))}
    >
      {#if thumb}<img src={thumb} alt="" />{/if}
      <span class="shade" style:opacity={hovered ? 0.5 : 0.1}></span>
    </button>
    {#if !collapsed}
      <button class="action" style:left="8px" style:opacity={hovered ? 1 : 0} aria-label="Dismiss screenshot" onclick={() => call("screenshot_dismiss")}>
        <img src={closeIcon} alt="" />
      </button>
      <button class="action" style:right="8px" style:opacity={hovered ? 1 : 0} aria-label="Copy screenshot" onclick={copy}>
        <img src={copyIcon} alt="" />
      </button>
      {#if s?.copied}<span class="tag" data-region>Copy’d</span>{/if}
    {/if}
  </div>
{/if}

<style>
  .preview {
    position: relative;
    flex: none;
    border-radius: 12px;
    box-shadow:
      0 4px 40px rgb(0 0 0 / 0.1),
      0 3px 20px rgb(0 0 0 / 0.12),
      0 3px 12px rgb(0 0 0 / 0.15),
      0 2px 8px rgb(0 0 0 / 0.2),
      0 1px 1px rgb(0 0 0 / 0.25);
  }
  .image {
    position: absolute;
    inset: 0;
    border-radius: 12px;
    overflow: hidden;
    background: #707070;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.14);
    cursor: pointer;
  }
  .image img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .shade {
    position: absolute;
    inset: 0;
    background: black;
    transition: opacity 120ms cubic-bezier(0.33, 1, 0.68, 1);
  }
  .action {
    position: absolute;
    top: 8px;
    width: 30px;
    height: 30px;
    border-radius: 15px;
    background: white;
    display: grid;
    place-items: center;
    transition:
      opacity 120ms cubic-bezier(0.33, 1, 0.68, 1),
      scale 90ms cubic-bezier(0.33, 1, 0.68, 1);
  }
  .action:hover {
    scale: 1.133;
  }
  .action:active {
    scale: 0.94;
  }
  .action img {
    width: 14px;
    height: 14px;
  }
  .tag {
    position: absolute;
    left: 50%;
    top: -13px;
    translate: -50% 0;
    width: 60px;
    height: 25px;
    border-radius: 13px;
    display: grid;
    place-items: center;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 500;
    font-size: 13px;
    pointer-events: none;
  }
</style>
