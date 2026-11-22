<!-- Appearance: the theme grid (bundled and user themes, live previews), then rows
     for screen brightness, the sidebar layout (which cards show, in what order,
     expanded at start), wallpaper and display. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { brightness, config } from "$lib/services";
  import Slider from "$lib/ui/Slider.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import Accordion from "./Accordion.svelte";
  import ThemeGrid from "./ThemeGrid.svelte";
  import chevron from "../../assets/pond/appearance/chevron.svg";
  import Icon from "$lib/ui/Icon.svelte";

  let { onnavigate, onedit }: { onnavigate: (page: string) => void; onedit: (target: { id: string | null; base: string }) => void } = $props();

  let expanded = $state("");
  const toggle = (name: string) => (expanded = expanded === name ? "" : name);

  // Sidebar cards: the configured ones in order, then the known ones that are off.
  const known: Record<string, string> = { clock: "Clock", workspaces: "Workspaces", media: "Media", notifications: "Notifications", installs: "Installs" };
  const cards = $derived(config.value?.sidebar.cards ?? []);
  const rows = $derived([
    ...cards.filter((c) => c in known).map((c) => ({ id: c, on: true })),
    ...Object.keys(known).filter((c) => !cards.includes(c)).map((c) => ({ id: c, on: false })),
  ]);
  function setCards(next: string[]) {
    // Keep names Vijver doesn't know yet (e.g. "installs") where they were.
    const unknown = cards.filter((c) => !(c in known));
    call("config_set", { key: "sidebar.cards", value: [...next, ...unknown] }).catch(console.warn);
  }
  function toggleCard(id: string, on: boolean) {
    const visible = rows.filter((r) => r.on).map((r) => r.id);
    setCards(on ? [...visible, id] : visible.filter((c) => c !== id));
  }
  function move(id: string, by: number) {
    const visible = rows.filter((r) => r.on).map((r) => r.id);
    const i = visible.indexOf(id);
    const j = i + by;
    if (i < 0 || j < 0 || j >= visible.length) return;
    [visible[i], visible[j]] = [visible[j], visible[i]];
    setCards(visible);
  }
  const shownCount = $derived(rows.filter((r) => r.on).length);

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

  <Accordion title="Sidebar" summary="{shownCount} cards" expanded={expanded === "sidebar"} ontoggle={() => toggle("sidebar")}>
    <div class="cards">
      {#each rows as r, i (r.id)}
        <div class="card-row" class:off={!r.on}>
          <span class="name">{known[r.id]}</span>
          {#if r.on}
            <button class="arrow" aria-label="Move {known[r.id]} up" disabled={i === 0} onclick={() => move(r.id, -1)}>
              <Icon src={chevron} width={16} height={16} rotate={180} />
            </button>
            <button class="arrow" aria-label="Move {known[r.id]} down" disabled={i === shownCount - 1} onclick={() => move(r.id, 1)}>
              <Icon src={chevron} width={16} height={16} />
            </button>
          {/if}
          <Toggle checked={r.on} label="Show {known[r.id]}" onchange={(v) => toggleCard(r.id, v)} />
        </div>
      {/each}
      <div class="card-row">
        <span class="name">Expanded when Vijver starts</span>
        <Toggle
          checked={config.value?.sidebar.expanded ?? true}
          label="Expanded when Vijver starts"
          onchange={(v) => call("config_set", { key: "sidebar.expanded", value: v }).catch(console.warn)}
        />
      </div>
    </div>
  </Accordion>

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
  .cards {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .card-row {
    height: 36px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 15px;
  }
  .card-row .name {
    flex: 1;
    opacity: 0.85;
  }
  .card-row.off .name {
    opacity: 0.45;
  }
  .arrow {
    width: 28px;
    height: 28px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    color: var(--text);
    opacity: 0.7;
  }
  .arrow:hover:not(:disabled) {
    background: var(--control-hover);
    opacity: 1;
  }
  .arrow:disabled {
    opacity: 0.2;
  }
</style>
