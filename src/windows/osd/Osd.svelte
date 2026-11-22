<!-- The feedback window (src-tauri/src/shell/osd.rs), used while the sidebar is
     collapsed or a fullscreen app covers it. Click-through; Rust sizes and places it. -->
<script lang="ts">
  import { audio, brightness, feedback, keyboard, theme } from "$lib/services";
  import { useTheme } from "$lib/theme/apply.svelte";
  import Slider from "$lib/ui/Slider.svelte";
  import BrightnessIndicator from "$lib/feedback/BrightnessIndicator.svelte";
  import KeyboardLayouts from "$lib/feedback/KeyboardLayouts.svelte";

  useTheme();

  // Keep the last kind while the window hides.
  let kind = $state<"volume" | "brightness" | "keyboard" | null>(null);
  $effect(() => {
    const k = feedback.value?.kind;
    if (k) kind = k;
  });
  const out = $derived(audio.value?.output);
</script>

{#if kind}
  <div class="card" class:translucent={theme.value?.translucent}>
    {#if kind === "volume" && out}
      <div class="slider">
        <Slider value={out.volume} muted={out.muted} width={132} trackColor="var(--sidebar-slider-track)" readonly />
      </div>
    {:else if kind === "brightness"}
      <BrightnessIndicator value={brightness.value?.value ?? 0} />
    {:else if kind === "keyboard" && keyboard.value}
      <KeyboardLayouts layouts={keyboard.value.layouts} index={keyboard.value.index} />
    {/if}
  </div>
{/if}

<style>
  .card {
    position: absolute;
    inset: 0;
    border-radius: var(--panel-window-radius, 8px); /* the DWM-rounded window corners */
    background: var(--panel-surface);
    box-shadow: inset 0 0 0 1px var(--panel-border);
    overflow: hidden;
  }
  .slider {
    position: absolute;
    left: 12px;
    top: 2px;
  }
</style>
