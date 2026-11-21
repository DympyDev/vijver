<!-- Pond settings/appearance/Panel.qml: the five theme discs, then rows for screen
     brightness, wallpaper and display. Vijver adds the sidebar layout (which cards
     show, in what order, expanded at start) and any themes from the themes folder. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { brightness, config, theme } from "$lib/services";
  import Slider from "$lib/ui/Slider.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import Accordion from "./Accordion.svelte";
  import ThemeButton, { type ThemeDisc } from "./ThemeButton.svelte";
  import northSymbol from "../../assets/pond/appearance/north-symbol.svg";
  import daylightSymbol from "../../assets/pond/appearance/daylight-symbol.svg";
  import unthemedSymbol from "../../assets/pond/appearance/unthemed-symbol.svg";
  import hazelSymbol from "../../assets/pond/appearance/hazel-symbol.svg";
  import wisteriaSymbol from "../../assets/pond/appearance/wisteria-symbol.svg";
  import chevron from "../../assets/pond/appearance/chevron.svg";
  import Icon from "$lib/ui/Icon.svelte";

  let { onnavigate }: { onnavigate: (page: string) => void } = $props();

  const alpha = (hex: string, a: number) => `color-mix(in srgb, ${hex} ${a * 100}%, transparent)`;
  const discs: ThemeDisc[] = [
    { key: "north", label: "North", x: 247, y: 2, turn: 0, hoverFill: alpha("#B4C7E8", 0.3), hoverGlyph: "#B4C7E8", activeFill: "#B4C7E8", activeGlyph: "#2F465C", labelColor: "#B4C7E8", symbol: northSymbol },
    { key: "daylight", label: "Daylight", x: 149, y: 101, turn: 0, hoverFill: "transparent", hoverGlyph: "#F5E4C8", activeFill: "transparent", activeGlyph: "#FFF2DD", gradient: "linear-gradient(180deg, #496070, #E7BDA7)", symbol: daylightSymbol },
    { key: "unthemed", label: "Unthemed", x: 247, y: 101, turn: 90, hoverFill: "#4C4C4C", hoverGlyph: "white", activeFill: "rgb(255 255 255 / 0.8)", activeGlyph: "#282828", symbol: unthemedSymbol },
    { key: "hazel", label: "Hazel", x: 345, y: 101, turn: 90, hoverFill: alpha("#D3A95A", 0.3), hoverGlyph: "#EBC98B", activeFill: "#EBC98B", activeGlyph: "#3C2E24", labelColor: "#EBC98B", symbol: hazelSymbol },
    { key: "wisteria", label: "Wisteria", x: 247, y: 199, turn: 45, hoverFill: alpha("#D1C9FF", 0.3), hoverGlyph: "#D1C9FF", activeFill: "#D1C9FF", activeGlyph: "#38224D", labelColor: "#D1C9FF", symbol: wisteriaSymbol },
  ];

  const current = $derived(theme.value?.id ?? "");
  const label = (key: string) => discs.find((d) => d.key === key)?.label ?? theme.value?.available.find((a) => a.id === key)?.label ?? key;
  let preview = $state("");
  const extra = $derived((theme.value?.available ?? []).filter((a) => !discs.some((d) => d.key === a.id)));
  const setTheme = (id: string) => call("theme_set", { id }).catch(console.warn);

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
  <span class="caption" style:left="60px" style:top="135px">Theme:</span>
  <span
    class="caption"
    style:left="469px"
    style:top="135px"
    style:opacity="1"
    style:color={discs.find((d) => d.key === current)?.labelColor ?? "color-mix(in srgb, var(--selection) 70%, transparent)"}
  >{label(current)}</span>
  <span class="caption" style:left="469px" style:top="159px" style:opacity={preview && preview !== current ? 0.7 : 0}>
    {preview && preview !== current ? label(preview) : ""}
  </span>
  {#each discs as d (d.key)}
    <ThemeButton
      theme={d}
      selected={current === d.key}
      onclick={() => setTheme(d.key)}
      onhover={(h) => (h ? (preview = d.key) : preview === d.key && (preview = ""))}
    />
  {/each}
</div>

<div class="fields">
  {#if extra.length}
    <Accordion title="Your themes" summary={extra.some((e) => e.id === current) ? label(current) : `${extra.length}`} expanded={expanded === "themes"} ontoggle={() => toggle("themes")}>
      <div class="list">
        {#each extra as t (t.id)}
          <button class="choice" class:on={t.id === current} onclick={() => setTheme(t.id)}>{t.label}</button>
        {/each}
      </div>
    </Accordion>
  {/if}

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
    position: relative;
    width: 580px;
    height: 320px;
  }
  .caption {
    position: absolute;
    height: 25px;
    line-height: 25px;
    font-size: 15px;
    color: var(--text);
    opacity: 0.7;
    transition: opacity 160ms cubic-bezier(0.33, 1, 0.68, 1);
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
  .list {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .choice {
    height: 32px;
    padding: 0 14px;
    border-radius: 16px;
    background: var(--accordion-row);
    color: var(--text);
    font-size: 14px;
  }
  .choice:hover {
    background: var(--control-hover);
  }
  .choice.on {
    background: var(--accent);
    color: var(--surface);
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
