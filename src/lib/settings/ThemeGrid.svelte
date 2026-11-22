<!-- The theme picker: a grid of tiles, each a small live preview drawn with that theme's
     own tokens (a sidebar strip and a panel over your wallpaper; glass themes blur it
     for real). Bundled and user themes side by side; the last tile opens the themes
     folder for adding your own. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { theme, wallpaper } from "$lib/services";

  type Summary = {
    id: string;
    label: string;
    description: string;
    translucent: boolean;
    user: boolean;
    tokens: Record<string, string | number>;
  };

  let themes = $state<Summary[]>([]);
  // Reload when the set of themes changes (a file added to the themes folder).
  const ids = $derived((theme.value?.available ?? []).map((a) => a.id).join(","));
  $effect(() => {
    void ids;
    call<Summary[]>("themes_list").then((t) => (themes = t)).catch(console.warn);
  });

  let backdrop = $state<string | null>(null);
  $effect(() => {
    void wallpaper.value?.revision;
    call<string | null>("wallpaper_data").then((d) => (backdrop = d)).catch(() => (backdrop = null));
  });

  const current = $derived(theme.value?.id ?? "");
  /** The theme's tokens as CSS variables, scoped to its tile. */
  const vars = (t: Summary) =>
    Object.entries(t.tokens)
      .map(([k, v]) => `--${k}: ${v}`)
      .join("; ");
  const gradient = (t: Summary) => {
    const g = t.tokens["panel-gradient"];
    return g && g !== "none" ? String(g) : null;
  };
  const choose = (id: string) => call("theme_set", { id }).catch(console.warn);
</script>

<div class="grid">
  {#each themes as t (t.id)}
    <button
      class="tile"
      class:selected={t.id === current}
      title={t.description || t.label}
      aria-pressed={t.id === current}
      onclick={() => choose(t.id)}
    >
      <span class="preview" style={vars(t)} class:glass={t.translucent}>
        <span class="desk" style:background-image={backdrop ? `url("${backdrop}")` : undefined}></span>
        <span class="strip">
          <span class="card clock"><span class="time">12:00</span><span class="bar"></span></span>
          <span class="card map">
            {#each { length: 6 } as _, i (i)}<span class="dot" class:win={i < 3}></span>{/each}
          </span>
          <span class="card controls">
            {#each { length: 3 } as _, i (i)}<span class="btn" class:on={i === 1}></span>{/each}
          </span>
        </span>
        <span class="panel" style:background={gradient(t) ?? "var(--panel-surface)"}>
          <span class="line"></span>
          <span class="line short"></span>
          <span class="slider"><span class="fill"></span><span class="knob"></span></span>
          <span class="chip"></span>
        </span>
      </span>
      <span class="name">
        {t.label}
        {#if t.user}<span class="tag">Yours</span>{/if}
      </span>
    </button>
  {/each}
  <button class="tile add" title="Open the themes folder: drop a theme file there and it shows up here" onclick={() => call("themes_open_folder").catch(console.warn)}>
    <span class="preview empty"><span class="plus">+</span></span>
    <span class="name">Add a theme</span>
  </button>
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 12px;
  }
  .tile {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 6px 6px 8px;
    border-radius: 16px;
    text-align: left;
    color: var(--text);
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .tile:hover {
    background: var(--control-hover);
  }
  .preview {
    position: relative;
    display: block;
    height: 96px;
    border-radius: 11px;
    overflow: hidden;
    background: #0d1018;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.08);
  }
  .tile.selected .preview {
    box-shadow: 0 0 0 2px var(--accent);
  }
  .desk {
    position: absolute;
    inset: 0;
    background: center / cover no-repeat;
    background-color: #1a2335;
  }
  /* The mini sidebar: three cards on the left edge, like the real one. */
  .strip {
    position: absolute;
    left: 6px;
    top: 6px;
    bottom: 6px;
    width: 40px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .card {
    display: block;
    border-radius: 6px;
    background: var(--sidebar-background);
    color: var(--sidebar-foreground);
  }
  .glass .card {
    background: var(--sidebar-card-fill);
    backdrop-filter: blur(6px) brightness(0.85);
    box-shadow: inset 0 0 0 1px var(--sidebar-card-outline);
  }
  .clock {
    height: 20px;
    padding: 3px 4px 0;
  }
  .time {
    display: block;
    font: 400 9px/1 var(--font-title);
  }
  .bar {
    display: block;
    height: 1.5px;
    margin-top: 3px;
    border-radius: 1px;
    background: var(--sidebar-foreground);
    opacity: 0.7;
  }
  .map {
    flex: 1;
    padding: 4px;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    align-content: start;
    gap: 3px;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    justify-self: center;
    background: var(--workspace-placeholder-color);
    transform: scale(0.4);
  }
  .dot.win {
    transform: none;
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--workspace-icon-outline);
  }
  .dot.win:first-child {
    background: var(--accent);
  }
  .controls {
    height: 13px;
    padding: 3px 4px;
    display: flex;
    gap: 2px;
  }
  .btn {
    flex: 1;
    border-radius: 2px;
    background: var(--sidebar-button-hover);
  }
  .btn.on {
    background: var(--sidebar-button-selected);
    box-shadow: inset 0 0 0 1px var(--sidebar-inner-outline);
  }
  /* A panel (popups, settings pages) to the right. */
  .panel {
    position: absolute;
    left: 54px;
    right: 8px;
    top: 14px;
    bottom: 14px;
    border-radius: 7px;
    padding: 7px;
    display: flex;
    flex-direction: column;
    gap: 5px;
    box-shadow: inset 0 0 0 1px var(--panel-border);
    backdrop-filter: blur(8px);
  }
  .line {
    display: block;
    height: 4px;
    width: 70%;
    border-radius: 2px;
    background: var(--text);
    opacity: 0.85;
  }
  .line.short {
    width: 45%;
    opacity: 0.45;
  }
  .slider {
    position: relative;
    display: block;
    height: 5px;
    margin-top: 3px;
    border-radius: 3px;
    background: var(--slider-track);
  }
  .fill {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 60%;
    border-radius: 3px;
    background: var(--slider-fill);
  }
  .knob {
    position: absolute;
    left: calc(60% - 4px);
    top: -2px;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--slider-fill);
  }
  .chip {
    display: block;
    width: 22px;
    height: 8px;
    margin-top: auto;
    border-radius: 4px;
    background: var(--accent);
  }
  .name {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 4px;
    font-size: 14px;
    opacity: 0.85;
  }
  .tile.selected .name {
    opacity: 1;
    font-weight: 500;
  }
  .tag {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 8px;
    background: var(--accordion-row);
    opacity: 0.8;
  }
  .empty {
    display: grid;
    place-items: center;
    background: transparent;
    box-shadow: none;
    border: 1px dashed var(--outline);
  }
  .plus {
    font-size: 26px;
    font-weight: 300;
    opacity: 0.5;
  }
  .add:hover .plus {
    opacity: 0.9;
  }
</style>
