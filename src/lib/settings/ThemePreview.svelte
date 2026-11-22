<!-- A small live picture of a theme: a sidebar strip and a panel over the wallpaper,
     drawn with that theme's own tokens (scoped to this element). Glass themes blur the
     wallpaper for real; corners and roundness follow the theme, scaled down. `zoom`
     scales the whole picture (the editor shows it larger). -->
<script lang="ts">
  import { desk } from "$lib/theme/desk.svelte";
  import { cssVars, deriveTokens } from "$lib/theme/derive";

  let {
    tokens,
    translucent,
    selected = false,
    zoom = 1,
  }: { tokens: Record<string, string | number>; translucent: boolean; selected?: boolean; zoom?: number } = $props();

  desk.use();
  /** Semantic tokens in, every per-element token out (scoped to this preview). */
  const full = $derived(deriveTokens(tokens));
  const vars = $derived(cssVars(full));
  const panel = $derived.by(() => {
    const g = full["panel-gradient"];
    return g && g !== "none" ? String(g) : "var(--panel-surface)";
  });
</script>

<span class="preview" class:glass={translucent} class:wall={full["card-backdrop"] === "wallpaper"} class:selected style="{vars}; zoom: {zoom}">
  <span class="desk" style:background-image={desk.url ? `url("${desk.url}")` : undefined}></span>
  <span class="strip">
    <span class="card clock"><span class="time">12:00</span><span class="bar"></span></span>
    <span class="card map">
      {#each { length: 6 } as _, i (i)}<span class="dot" class:win={i < 3}></span>{/each}
    </span>
    <span class="card controls">
      {#each { length: 3 } as _, i (i)}<span class="btn" class:on={i === 1}></span>{/each}
    </span>
  </span>
  <span class="panel" style:background={panel}>
    <span class="line"></span>
    <span class="line short"></span>
    <span class="slider"><span class="fill"></span><span class="knob"></span></span>
    <span class="chip"></span>
  </span>
</span>

<style>
  .preview {
    position: relative;
    display: block;
    height: 96px;
    border-radius: 11px;
    overflow: hidden;
    background: #0d1018;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.08);
  }
  .preview.selected {
    box-shadow: 0 0 0 2px var(--accent);
  }
  .desk {
    position: absolute;
    inset: 0;
    background: center / cover no-repeat;
    background-color: #1a2335;
  }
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
    border-radius: calc(var(--card-radius, 16px) * 0.375);
    background: var(--sidebar-background);
    color: var(--sidebar-foreground);
  }
  /* Glass: the card colour at its opacity over what's behind (the wallpaper stands in
     for the windows), plus the sheen; blurred only with the wallpaper option. */
  .glass .card {
    background:
      linear-gradient(150deg, rgb(255 255 255 / calc(var(--card-sheen, 0) * 0.16)), transparent 45%),
      var(--sidebar-card-fill);
    box-shadow: inset 0 0 0 1px var(--sidebar-card-outline);
  }
  .glass.wall .card {
    /* The preview is about 1/6 of the sidebar's size. */
    backdrop-filter: blur(calc(var(--card-blur, 24px) / 6)) saturate(var(--card-saturation, 1));
  }
  .clock {
    height: 20px;
    padding: 3px 4px 0;
  }
  .time {
    display: block;
    font: 400 9px/1 var(--font-clock, "Advent Pro"), sans-serif;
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
    border-radius: calc(var(--control-roundness, 1) * 50%);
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
    border-radius: calc(var(--card-radius, 16px) * 0.125);
    background: var(--sidebar-button-hover);
  }
  .btn.on {
    background: var(--sidebar-button-selected);
    box-shadow: inset 0 0 0 1px var(--sidebar-inner-outline);
  }
  .panel {
    position: absolute;
    left: 54px;
    right: 8px;
    top: 14px;
    bottom: 14px;
    border-radius: calc(var(--panel-radius, 8px) * 0.875);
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
    border-radius: calc(var(--control-roundness, 1) * 3px);
    background: var(--slider-track);
  }
  .fill {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 60%;
    border-radius: calc(var(--control-roundness, 1) * 3px);
    background: var(--slider-fill);
  }
  .knob {
    position: absolute;
    left: calc(60% - 4px);
    top: -2px;
    width: 9px;
    height: 9px;
    border-radius: calc(var(--control-roundness, 1) * 50%);
    background: var(--slider-fill);
  }
  .chip {
    display: block;
    width: 22px;
    height: 8px;
    margin-top: auto;
    border-radius: calc(var(--control-roundness, 1) * 4px);
    background: var(--accent);
  }
</style>
