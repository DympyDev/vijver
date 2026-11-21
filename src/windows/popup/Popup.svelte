<!-- The shared popup window (src-tauri/src/shell/popup.rs). Renders whichever popup is
     open, reports its size so the window hugs the panel, and closes on Escape or when
     it loses focus (Pond's PanelDismissWindow). -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { popup, theme } from "$lib/services";
  import { useTheme } from "$lib/theme/apply.svelte";
  import Calendar from "$lib/popups/Calendar.svelte";

  useTheme();

  const name = $derived(popup.value?.name ?? null);
  const t = $derived(theme.value);
  // Pond PanelBackground: a theme gradient if it has one, else the panel surface.
  const gradient = $derived(t?.tokens["calendar-gradient"] && t.tokens["calendar-gradient"] !== "none" ? String(t.tokens["calendar-gradient"]) : null);

  let width = $state(0);
  let height = $state(0);
  $effect(() => {
    if (name && width && height) call("popup_resize", { width, height }).catch(console.warn);
  });

  const close = () => call("popup_close").catch(console.warn);
</script>

<svelte:window onblur={close} onkeydown={(e) => e.key === "Escape" && close()} />

{#if name}
  <div
    class="panel"
    class:translucent={t?.translucent}
    style:background={gradient ?? "var(--panel-surface)"}
    bind:clientWidth={width}
    bind:clientHeight={height}
  >
    {#if name === "calendar"}
      <Calendar />
    {/if}
  </div>
{/if}

<style>
  .panel {
    position: absolute;
    left: 0;
    top: 0;
    border-radius: 8px; /* matches the DWM-rounded window corners */
    box-shadow: inset 0 0 0 1px var(--panel-border);
    overflow: hidden;
  }
  .panel:not(.translucent) {
    background-color: var(--panel-surface);
  }
</style>
