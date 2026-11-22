<!-- System monitor: CPU, memory, GPU and network, each a row with its value and a
     sparkline of the last 30 samples (src-tauri/src/services/sysmon.rs samples every
     [widgets.system] interval seconds while this card is in the sidebar). Collapsed:
     the percentages stacked with small bars. -->
<script lang="ts">
  import { untrack } from "svelte";
  import Card from "$lib/ui/Card.svelte";
  import { sysmon } from "$lib/services";
  import { collapseHeight, collapseWidth, lerp, ramp } from "$lib/motion";
  import { widgetSettings } from "./widgets";

  let { progress }: { progress: number } = $props();

  const opts = $derived(widgetSettings("system"));
  const m = $derived(sysmon.value);
  const SAMPLES = 30;

  // History per metric, newest last. Network graphs share one scale (the busier one).
  let history = $state<Record<string, number[]>>({ cpu: [], mem: [], gpu: [], down: [], up: [] });
  $effect(() => {
    const s = m;
    if (!s) return;
    // Read the old history untracked: this effect writes it, and must only re-run on a
    // new sample (reading it tracked would loop and stall every card in the sidebar).
    const old = untrack(() => history);
    const push = (k: string, v: number) => [...(old[k] ?? []), v].slice(-SAMPLES);
    history = {
      cpu: push("cpu", s.cpu),
      mem: push("mem", s.memTotal ? s.memUsed / s.memTotal : 0),
      gpu: push("gpu", s.gpu ?? 0),
      down: push("down", s.down),
      up: push("up", s.up),
    };
  });
  const netScale = $derived(Math.max(128 * 1024, ...history.down, ...history.up));

  const pct = (v: number) => `${Math.round(v * 100)}%`;
  const gib = (b: number) => (b / 1024 ** 3).toFixed(b >= 10 * 1024 ** 3 ? 0 : 1);
  function rate(b: number) {
    if (b >= 1024 ** 2) return `${(b / 1024 ** 2).toFixed(b >= 10 * 1024 ** 2 ? 0 : 1)} MB/s`;
    return `${Math.round(b / 1024)} KB/s`;
  }

  type Row = { key: string; label: string; short: string; value: string; level: number; series: number[]; scale: number };
  const rows = $derived.by((): Row[] => {
    if (!m) return [];
    const out: Row[] = [
      { key: "cpu", label: "CPU", short: "CPU", value: pct(m.cpu), level: m.cpu, series: history.cpu, scale: 1 },
      {
        key: "mem",
        label: "Memory",
        short: "RAM",
        value: `${gib(m.memUsed)} / ${gib(m.memTotal)} GB`,
        level: m.memTotal ? m.memUsed / m.memTotal : 0,
        series: history.mem,
        scale: 1,
      },
    ];
    if (opts.gpu && m.gpu !== null) out.push({ key: "gpu", label: "GPU", short: "GPU", value: pct(m.gpu), level: m.gpu, series: history.gpu, scale: 1 });
    if (opts.network) {
      out.push({ key: "down", label: "Download", short: "↓", value: rate(m.down), level: m.down / netScale, series: history.down, scale: netScale });
      out.push({ key: "up", label: "Upload", short: "↑", value: rate(m.up), level: m.up / netScale, series: history.up, scale: netScale });
    }
    return out;
  });

  /** A filled sparkline path in a w × h box (0..scale maps to the full height). */
  function spark(series: number[], scale: number, w: number, h: number) {
    if (series.length < 2) return "";
    const step = w / (SAMPLES - 1);
    const x0 = w - (series.length - 1) * step;
    const pts = series.map((v, i) => `${(x0 + i * step).toFixed(1)},${(h - Math.min(1, v / scale) * (h - 2)).toFixed(1)}`);
    return `M${x0.toFixed(1)},${h} L${pts.join(" L")} L${w},${h} Z`;
  }

  const wp = $derived(collapseWidth(progress));
  const hp = $derived(collapseHeight(progress));
  const collapsed = $derived(progress >= 0.56);
  const ROW = 30, C_ROW = 34;
  const compactRows = $derived(rows.filter((r) => r.key !== "up"));
  const height = $derived(m ? lerp(12 + rows.length * ROW, 8 + compactRows.length * C_ROW, hp) : 48);
  const width = $derived(lerp(156, 48, wp));
</script>

<Card {width} {height} radius={lerp(12, 16, wp)}>
  {#if !m}
    <span class="waiting">Reading system load…</span>
  {:else if collapsed}
    {#each compactRows as r, i (r.key)}
      <div class="compact" style:top="{6 + i * C_ROW}px" title="{r.label}: {r.value}">
        <span class="short">{r.short}</span>
        <span class="num">{r.key === "down" ? rate(m.down).replace(" ", "").replace("/s", "") : pct(r.level)}</span>
        <span class="bar"><span class="fill" style:width="{Math.min(1, r.level) * 100}%"></span></span>
      </div>
    {/each}
  {:else}
    {#each rows as r, i (r.key)}
      <div class="row" style:top="{6 + i * ROW}px" style:opacity={1 - ramp(progress, 0.3, 0.56)}>
        {#if opts.graphs}
          <svg class="graph" viewBox="0 0 140 26" preserveAspectRatio="none" aria-hidden="true">
            <path d={spark(r.series, r.scale, 140, 26)} />
          </svg>
        {/if}
        <span class="label">{r.label}</span>
        <span class="value">{r.value}</span>
      </div>
    {/each}
  {/if}
</Card>

<style>
  .waiting {
    position: absolute;
    left: 16px;
    top: 16px;
    font-size: 12px;
    opacity: 0.5;
    white-space: nowrap;
  }
  .row {
    position: absolute;
    left: 8px;
    right: 8px;
    height: 26px;
    display: flex;
    align-items: center;
    padding: 0 6px;
    border-radius: 6px;
    overflow: hidden;
    color: var(--sidebar-foreground);
  }
  .graph {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .graph path {
    fill: color-mix(in srgb, var(--accent) 22%, transparent);
    stroke: color-mix(in srgb, var(--accent) 60%, transparent);
    stroke-width: 1;
    vector-effect: non-scaling-stroke;
  }
  .label {
    position: relative;
    flex: 1;
    font-size: 12px;
    opacity: 0.6;
  }
  .value {
    position: relative;
    font-size: 12px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .compact {
    position: absolute;
    left: 4px;
    width: 40px;
    height: 30px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    color: var(--sidebar-foreground);
  }
  .short {
    font-size: 8px;
    letter-spacing: 0.3px;
    opacity: 0.5;
  }
  .num {
    font-size: 10px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .bar {
    width: 28px;
    height: 3px;
    border-radius: calc(var(--control-roundness, 1) * 2px);
    background: var(--sidebar-divider);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--accent);
  }
</style>
