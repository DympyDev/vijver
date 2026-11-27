<!-- Appearance: the theme grid (bundled and user themes, live previews), then rows
     for screen brightness, the sidebar (its own page: widgets, their order and
     settings), wallpaper and display. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { brightness, config, pluginUpdates } from "$lib/services";
  import Slider from "$lib/ui/Slider.svelte";
  import Accordion from "./Accordion.svelte";
  import ThemeGrid from "./ThemeGrid.svelte";
  import { widgetInfo } from "$lib/cards/widgets";

  let {
    onnavigate,
    onedit,
    onpage,
  }: {
    onnavigate: (page: string) => void;
    onedit: (target: { id: string | null; base: string }) => void;
    /** Open another settings page (e.g. "sidebar"). */
    onpage: (page: string) => void;
  } = $props();

  let expanded = $state("");
  const toggle = (name: string) => (expanded = expanded === name ? "" : name);

  const updateCount = $derived(Object.keys(pluginUpdates.value?.available ?? {}).length);
  const shownCount = $derived(
    new Set([...(config.value?.sidebar.cards ?? []), ...(config.value?.sidebar.bottom ?? [])].filter((c) => widgetInfo(c))).size,
  );

  const b = $derived(brightness.value);
</script>

<div class="themes">
  <ThemeGrid {onedit} />
</div>

<div class="fields">
  <Accordion
    title="Screen brightness"
    summary={b?.available ? `${Math.round(b.value * 100)}%` : "Unavailable"}
    disabled={!b?.available}
    expanded={expanded === "brightness" && !!b?.available}
    ontoggle={() => toggle("brightness")}
  >
    {#if b?.available}
      <div class="slider">
        <Slider value={b.value} width={480} oninput={(v) => call("brightness_set", { value: v }).catch(console.warn)} />
      </div>
    {/if}
  </Accordion>

  <Accordion
    title="Sidebar"
    summary={updateCount ? `${shownCount} widgets · ${updateCount} ${updateCount === 1 ? "update" : "updates"}` : `${shownCount} widgets`}
    navigation
    ontoggle={() => onpage("sidebar")}
  />

  <Accordion title="Wallpaper" summary="Windows" navigation ontoggle={() => onnavigate("ms-settings:personalization-background")} />
  <Accordion title="Display" summary="Windows" navigation ontoggle={() => onnavigate("ms-settings:display")} />
</div>

<style>
  .themes {
    padding: 0 30px 20px;
  }
  .fields {
    padding: 0 30px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .slider {
    padding-top: 5px;
  }
</style>
