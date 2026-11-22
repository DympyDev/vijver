<!-- The shared popup window (src-tauri/src/shell/popup.rs). Renders whichever popup is
     open, reports its size so the window hugs the panel, and closes on Escape or when
     it loses focus (Pond's PanelDismissWindow). -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { popup, theme } from "$lib/services";
  import { themeTokens, useTheme } from "$lib/theme/apply.svelte";
  import Calendar from "$lib/popups/Calendar.svelte";
  import AudioPanel from "$lib/panels/AudioPanel.svelte";
  import BatteryPanel from "$lib/panels/BatteryPanel.svelte";
  import WifiPanel from "$lib/panels/WifiPanel.svelte";
  import BluetoothPanel from "$lib/panels/BluetoothPanel.svelte";
  import NotificationCenter from "$lib/popups/NotificationCenter.svelte";

  useTheme();

  const name = $derived(popup.value?.name ?? null);
  const t = $derived(theme.value);
  // Pond PanelBackground: a theme gradient if it has one (the calendar has its own
  // token), else the panel surface.
  const gradient = $derived.by(() => {
    const g = themeTokens.value[name === "calendar" ? "calendar-gradient" : "panel-gradient"];
    return g && g !== "none" ? String(g) : null;
  });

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
    {:else if name === "battery"}
      <BatteryPanel />
    {:else if name === "audio"}
      <AudioPanel />
    {:else if name === "wifi"}
      <WifiPanel />
    {:else if name === "bluetooth"}
      <BluetoothPanel />
    {:else if name === "notifications"}
      <NotificationCenter />
    {/if}
  </div>
{/if}

<style>
  .panel {
    position: absolute;
    left: 0;
    top: 0;
    border-radius: var(--panel-window-radius, 8px); /* matches the DWM-rounded window corners */
    box-shadow: inset 0 0 0 1px var(--panel-border);
    overflow: hidden;
  }
  .panel:not(.translucent) {
    background-color: var(--panel-surface);
  }
</style>
