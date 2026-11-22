<!-- Weather from Open-Meteo (src-tauri/src/services/weather.rs): the place, current
     conditions and temperature, and the next hours or days ([widgets.weather]
     forecast). Collapsed: icon and temperature. Without a place, a button opens the
     widget's settings. -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import { call } from "$lib/bridge";
  import { weather } from "$lib/services";
  import { collapseHeight, collapseWidth, lerp, ramp } from "$lib/motion";
  import WeatherIcon from "$lib/weather/WeatherIcon.svelte";
  import { describe } from "$lib/weather/conditions";
  import { widgetSettings } from "./widgets";

  let { progress }: { progress: number } = $props();

  const opts = $derived(widgetSettings("weather"));
  const w = $derived(weather.value);
  const ok = $derived(w?.status === "ok" && !!w.current);
  const c = $derived(w?.current);
  const deg = (t: number) => `${Math.round(t)}°`;
  const windUnit = $derived(w?.units === "imperial" ? "mph" : "km/h");

  type Column = { key: string; label: string; code: number; day: boolean; temp: string; precip: number };
  const columns = $derived.by((): Column[] => {
    if (!w || opts.forecast === "none") return [];
    if (opts.forecast === "days")
      return w.days.slice(1, 5).map((d) => ({
        key: d.date,
        label: new Date(`${d.date}T12:00`).toLocaleDateString(undefined, { weekday: "short" }).replace(/\.$/, ""),
        code: d.code,
        day: true,
        temp: `${Math.round(d.max)}/${Math.round(d.min)}`,
        precip: d.precip,
      }));
    return w.hours.slice(0, 4).map((h) => ({ key: h.time, label: h.time, code: h.code, day: h.day, temp: deg(h.temp), precip: h.precip }));
  });

  const tooltip = $derived(
    ok && c
      ? `${w!.place}: ${describe(c.code)}, feels like ${deg(c.feels)}, wind ${Math.round(c.wind)} ${windUnit}, humidity ${Math.round(c.humidity)}%` +
          (w!.updated ? `. Updated ${new Date(w!.updated).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}` : "")
      : undefined,
  );

  const wp = $derived(collapseWidth(progress));
  const hp = $derived(collapseHeight(progress));
  const collapsed = $derived(progress >= 0.56);
  const expandedHeight = $derived(ok ? 88 + (columns.length ? 64 : 0) : 48);
  const height = $derived(lerp(expandedHeight, ok ? 60 : 48, hp));
  const width = $derived(lerp(156, 48, wp));
  const detail = $derived(1 - ramp(progress, 0, 0.3));

  const openSettings = () => call("settings_open_page", { page: "sidebar" }).catch(console.warn);
</script>

<Card {width} {height} radius={lerp(12, 16, wp)}>
  {#if !ok}
    {@const needsPlace = !w || w.status === "no-place" || w.status === "not-found"}
    <button
      class="message"
      disabled={!needsPlace}
      onclick={openSettings}
      title={w?.status === "error" ? w.error : needsPlace ? "Set the place in Settings" : undefined}
    >
      <WeatherIcon code={3} size={18} />
      <span class="text" style:opacity={detail}>
        {#if w?.status === "no-place"}Set your place
        {:else if w?.status === "not-found"}No place "{opts.place}"
        {:else if w?.status === "error"}Weather unavailable
        {:else}Loading weather…{/if}
      </span>
    </button>
  {:else if c}
    <div class="body" title={tooltip}>
      {#if collapsed}
        <div class="compact">
          <WeatherIcon code={c.code} day={c.day} size={24} />
          <span class="small-temp">{deg(c.temp)}</span>
        </div>
      {:else}
        <span class="place" style:opacity={0.55 * detail}>{w!.place}</span>
        <div class="now">
          <WeatherIcon code={c.code} day={c.day} size={34} />
          <span class="temp">{deg(c.temp)}</span>
        </div>
        <span class="condition" style:opacity={0.75 * detail}>{describe(c.code)} · feels {deg(c.feels)}</span>
        {#if columns.length}
          <div class="forecast" style:opacity={detail}>
            {#each columns as col (col.key)}
              <div class="col" title={col.precip ? `${Math.round(col.precip)}% chance of rain` : undefined}>
                <span class="when">{col.label}</span>
                <WeatherIcon code={col.code} day={col.day} size={20} />
                <span class="t">{col.temp}</span>
              </div>
            {/each}
          </div>
        {/if}
      {/if}
    </div>
  {/if}
</Card>

<style>
  .message {
    position: absolute;
    inset: 4px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding-left: 11px;
    border-radius: 12px;
    color: var(--sidebar-foreground);
    font-weight: 500;
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
  }
  .message .text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .message:not(:disabled):hover {
    background: var(--install-hover);
  }
  .message:disabled {
    cursor: default;
  }
  .body {
    position: absolute;
    inset: 0;
    padding: 10px 12px 0 14px;
    display: flex;
    flex-direction: column;
    color: var(--sidebar-foreground);
  }
  .place {
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .now {
    margin-top: 4px;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .temp {
    font: 400 32px/36px var(--font-clock-face);
    letter-spacing: -0.5px;
  }
  .condition {
    margin-top: 2px;
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .forecast {
    margin-top: 10px;
    padding-top: 8px;
    border-top: 1px solid var(--sidebar-divider);
    display: grid;
    grid-template-columns: repeat(4, 1fr);
  }
  .col {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
  }
  .when {
    font-size: 10px;
    opacity: 0.55;
    white-space: nowrap;
  }
  .t {
    font-size: 11px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .compact {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
  }
  .small-temp {
    font-size: 12px;
    font-weight: 500;
  }
</style>
