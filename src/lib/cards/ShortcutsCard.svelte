<!-- Shortcuts: pinned apps in a grid ([widgets.shortcuts] rows × columns, 2 × 3 by
     default) for one-click starts; collapsed, a single column. Apps are Start-menu ids
     (the launcher's index), launched like the launcher does. Empty slots show dots so
     the grid keeps its shape; with nothing pinned, a button opens its settings. -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import { call } from "$lib/bridge";
  import { appIcon } from "$lib/icons.svelte";
  import { collapseHeight, collapseWidth, lerp, ramp } from "$lib/motion";
  import { widgetSettings } from "./widgets";

  let { progress }: { progress: number } = $props();

  type App = { id: string; name: string; iconKey: string };
  let apps = $state<App[]>([]);
  const opts = $derived(widgetSettings("shortcuts"));
  const pinned = $derived((opts.apps as string[]) ?? []);
  // Re-read the index when the pins change (a newly installed app may be pinned).
  $effect(() => {
    void pinned.length;
    call<App[]>("launcher_apps").then((a) => (apps = a)).catch(console.warn);
  });
  const byId = $derived(new Map(apps.map((a) => [a.id, a])));

  const rows = $derived(Math.max(1, Math.min(4, Math.round(Number(opts.rows)))));
  const cols = $derived(Math.max(2, Math.min(4, Math.round(Number(opts.columns)))));
  const slots = $derived(rows * cols);
  const shown = $derived(pinned.slice(0, slots));

  const wp = $derived(collapseWidth(progress));
  const hp = $derived(collapseHeight(progress));
  const collapsed = $derived(progress >= 0.56);

  // Expanded: the minimap's metrics (10 px padding, 8 px columns, 10 px rows); controls
  // shrink with four columns. Collapsed: one 32 px column at a 40 px pitch.
  const PAD = 10, GAP = 8, ROW_GAP = 10, INNER = 156 - PAD * 2;
  const cell = $derived((INNER - (cols - 1) * GAP) / cols);
  const control = $derived(Math.min(40, cell));
  const expandedHeight = $derived(PAD * 2 + rows * control + (rows - 1) * ROW_GAP);
  const collapsedHeight = $derived(8 + Math.max(1, shown.length) * 40);
  const empty = $derived(pinned.length === 0);
  const height = $derived(empty ? 48 : lerp(expandedHeight, collapsedHeight, hp));
  const width = $derived(lerp(156, 48, wp));

  function place(i: number) {
    const col = i % cols, row = Math.floor(i / cols);
    const ex = PAD + col * (cell + GAP) + (cell - control) / 2;
    const ey = PAD + row * (control + ROW_GAP);
    return { x: lerp(ex, 8, wp), y: lerp(ey, 8 + i * 40, hp), size: lerp(control, 32, wp) };
  }

  const launch = (id: string) => call("launcher_launch", { id }).catch(console.warn);
  const openSettings = () => call("settings_open_page", { page: "sidebar" }).catch(console.warn);
</script>

<Card {width} {height} radius={lerp(12, 16, wp)}>
  {#if empty}
    <button class="pin" onclick={openSettings} title="Pin apps in Settings">
      <span class="plus">+</span>
      <span class="label" style:opacity={1 - ramp(progress, 0, 0.3)}>Pin apps</span>
    </button>
  {:else}
    {#each { length: slots } as _, i (i)}
      {@const id = shown[i]}
      {@const p = place(i)}
      {#if id}
        {@const app = byId.get(id)}
        {@const icon = appIcon(app?.iconKey)}
        <button
          class="app"
          style:left="{p.x}px"
          style:top="{p.y}px"
          style:width="{p.size}px"
          style:height="{p.size}px"
          title={app?.name ?? "Not installed"}
          aria-label={app?.name ?? "Not installed"}
          disabled={apps.length > 0 && !app}
          onclick={() => launch(id)}
        >
          {#if icon}
            <img src={icon.url} alt="" style:width="{p.size * 0.6}px" style:height="{p.size * 0.6}px" />
          {:else}
            <span class="missing"></span>
          {/if}
        </button>
      {:else if !collapsed}
        <span
          class="slot"
          style:left="{p.x + p.size / 2 - 2}px"
          style:top="{p.y + p.size / 2 - 2}px"
          style:opacity={1 - ramp(progress, 0, 0.3)}
        ></span>
      {/if}
    {/each}
  {/if}
</Card>

<style>
  .app {
    position: absolute;
    display: grid;
    place-items: center;
    border-radius: calc(var(--control-roundness, 1) * 50%);
    box-shadow: inset 0 0 0 1px var(--workspace-icon-outline);
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .app:hover:not(:disabled) {
    background: var(--workspace-control-hover);
  }
  .app:disabled {
    opacity: 0.4;
  }
  .app img {
    display: block;
    object-fit: contain;
    pointer-events: none;
  }
  .missing {
    width: 40%;
    height: 40%;
    border-radius: calc(var(--control-roundness, 1) * 50%);
    background: var(--workspace-placeholder-color);
  }
  .slot {
    position: absolute;
    width: 4px;
    height: 4px;
    border-radius: calc(var(--control-roundness, 1) * 2px);
    background: var(--workspace-placeholder-color);
  }
  .pin {
    position: absolute;
    inset: 4px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding-left: 12px;
    border-radius: 12px;
    color: var(--sidebar-foreground);
    font-weight: 500;
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .pin:hover {
    background: var(--install-hover);
  }
  .plus {
    width: 16px;
    flex: none;
    font-size: 18px;
    line-height: 1;
    text-align: center;
    opacity: 0.8;
  }
</style>
