<!-- Port of Pond's calendar/Clock.qml: time, date chip and (on laptops) a battery bar.
     Click the time for the calendar. Collapsed: stacked hh / mm / weekday / day plus a
     battery glyph. Follows the system 12/24-hour setting (Pond is 12-hour only). -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import { call } from "$lib/bridge";
  import { battery, theme } from "$lib/services";
  import { collapseHeight, collapseWidth, lerp, ramp } from "$lib/motion";
  import { widgetSettings } from "./widgets";
  import outlineIcon from "../../assets/pond/battery/outline.svg";
  import boltIcon from "../../assets/pond/battery/bolt.svg";

  let { progress }: { progress: number } = $props();

  let now = $state(new Date());
  $effect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const tick = () => {
      now = new Date();
      timer = setTimeout(tick, 60_000 - (Date.now() % 60_000) + 20);
    };
    tick();
    return () => clearTimeout(timer);
  });

  const opts = $derived(widgetSettings("clock"));
  const systemHour12 = /^h1[12]$/.test(new Intl.DateTimeFormat(undefined, { hour: "numeric" }).resolvedOptions().hourCycle ?? "");
  const hour12 = $derived(opts.hours === "12" || (opts.hours === "system" && systemHour12));
  const h = $derived(now.getHours());
  const mm = $derived(String(now.getMinutes()).padStart(2, "0"));
  const hourText = $derived(hour12 ? String(h % 12 || 12) : String(h));
  const period = $derived(hour12 ? (h < 12 ? "AM" : "PM") : "");
  const weekday = $derived(now.toLocaleDateString(undefined, { weekday: "short" }).replace(/\.$/, ""));

  const b = $derived(battery.value);
  const present = $derived(!!b?.present && opts.battery === true);
  const level = $derived(Math.round(b?.percentage ?? 0));
  const low = $derived(present && !b?.charging && level <= 10);
  const lowColor = $derived(level <= 3 ? "var(--battery-critical)" : level <= 5 ? "var(--battery-very-low)" : "var(--battery-low)");
  const batteryColor = $derived(b?.charging ? "var(--battery-charging)" : low ? lowColor : "var(--sidebar-foreground)");

  const wp = $derived(collapseWidth(progress));
  const hp = $derived(collapseHeight(progress));
  const collapsed = $derived(progress >= 0.56);
  const translucent = $derived(theme.value?.translucent ?? true);
  const height = $derived(lerp(present ? (low ? 115 : 75) : 58, present ? 155 : 113, hp));

  let timeHover = $state(false);
  let batteryHover = $state(false);
  const openCalendar = () => call("popup_toggle", { name: "calendar" }).catch(console.warn);
  const openBattery = () => call("popup_toggle", { name: "battery" }).catch(console.warn);
</script>

<Card width={lerp(156, 48, wp)} {height} radius={lerp(12, 16, wp)}>
  {#if !collapsed}
    <div class="expanded">
      <button
        class="time-hit"
        aria-label="Open calendar"
        onclick={openCalendar}
        onpointerenter={() => (timeHover = true)}
        onpointerleave={() => (timeHover = false)}
      >
        {#if present}<span class="time-hover" class:on={timeHover}></span>{/if}
        {#if translucent && !present}<span class="time-hover whole" class:on={timeHover}></span>{/if}
        <span class="time-row">
          <span class="time">{hourText}:{mm}</span>
          {#if period}<span class="period">{period}</span>{/if}
        </span>
        <span class="chip">
          <span class="weekday">{weekday}</span>
          <span class="day">{now.getDate()}</span>
        </span>
      </button>
      {#if present}
        <button
          class="battery-hit"
          class:low
          style:height="{low ? 57 : 17}px"
          aria-label="Battery {level}%{b?.charging ? ', charging' : ''}"
          onclick={openBattery}
          onpointerenter={() => (batteryHover = true)}
          onpointerleave={() => (batteryHover = false)}
        >
          <span class="battery-hover" class:on={batteryHover} style:--low={lowColor}></span>
        </button>
        <span class="track" style:background={low ? lowColor : "var(--sidebar-foreground)"}></span>
        <span
          class="fill"
          style:width="{(132 * level) / 100}px"
          style:background={batteryColor}
          style:opacity={low || b?.charging || batteryHover ? 1 : 0.7}
        ></span>
        {#if batteryHover}
          <span class="badge" style:left="{Math.max(12, Math.min(144 - 34, 12 + (132 * level) / 100 - 34))}px" style:background={batteryColor}>
            {level}%
          </span>
        {/if}
        {#if low}
          <span class="banner" style:--low={lowColor}>Battery at {level}%</span>
        {/if}
      {/if}
    </div>
  {:else}
    <button class="collapsed" aria-label="Open calendar" onclick={openCalendar}>
      <span class="c" style:top="14px" style:opacity={ramp(hp, 0, 0.32)}>{String(hour12 ? h % 12 || 12 : h).padStart(2, "0")}</span>
      <span class="c" style:top="27px" style:opacity={ramp(hp, 0.12, 0.44)}>{mm}</span>
      {#if period}<span class="c" style:top="40px" style:opacity={0.3 * ramp(hp, 0.24, 0.56)}>{period}</span>{/if}
      <span class="divider" style:top="63px" style:opacity={ramp(hp, 0.36, 0.68)}></span>
      <span class="c" style:top="73px" style:opacity={0.5 * ramp(hp, 0.48, 0.8)}>{weekday.slice(0, 2).toUpperCase()}</span>
      <span class="c" style:top="86px" style:opacity={ramp(hp, 0.6, 0.92)}>{String(now.getDate()).padStart(2, "0")}</span>
      {#if present}
        <span class="divider" style:top="110px"></span>
      {/if}
    </button>
    {#if present}
      <!-- Pond: the battery glyph is its own target and opens the battery popup. -->
      <button
        class="glyph-box"
        aria-label="Battery {level}%{b?.charging ? ', charging' : ''}"
        style:background={low ? `color-mix(in srgb, ${lowColor} 10%, transparent)` : "transparent"}
        onclick={openBattery}
      >
        <span class="glyph" style:color={low || b?.charging ? batteryColor : "var(--text)"}>
          <Icon src={outlineIcon} width={16} height={16} />
          <span class="glyph-fill" style:height="{(9 * level) / 100}px"></span>
          <!-- Pond battery/Indicator.qml: a 5x10 bolt just right of the outline. -->
          {#if b?.charging}<span class="bolt"><Icon src={boltIcon} width={5} height={10} /></span>{/if}
        </span>
      </button>
    {/if}
  {/if}
</Card>

<style>
  .expanded {
    position: absolute;
    inset: 0;
    width: 156px;
  }
  .time-hit {
    position: absolute;
    left: 0;
    top: 0;
    width: 156px;
    height: 58px;
  }
  .time-hover {
    position: absolute;
    left: 4px;
    top: 4px;
    width: 148px;
    height: 50px;
    border-radius: 8px 8px 2px 2px;
    background: color-mix(in srgb, var(--sidebar-foreground) 8%, transparent);
    opacity: 0;
  }
  .time-hover.whole {
    border-radius: 8px;
  }
  .time-hover.on {
    opacity: 1;
  }
  .time-row {
    position: absolute;
    left: 12px;
    top: 8px;
    height: 42px;
    display: flex;
    align-items: baseline;
    gap: 4px;
  }
  .time {
    font: 400 39px/42px var(--font-clock-face);
    letter-spacing: -1.17px;
  }
  .period {
    font: 500 11px/1 var(--font-ui);
    letter-spacing: 0.11px;
    opacity: 0.7;
  }
  .chip {
    position: absolute;
    left: 104px;
    top: 9px;
    width: 40px;
    height: 40px;
    border-radius: 6px;
    box-shadow: inset 0 0 0 1px var(--clock-chip-border);
    font: 400 13px/1 var(--font-ui);
    text-align: center;
  }
  .weekday,
  .day {
    position: absolute;
    left: 1px;
    right: 1px;
  }
  .weekday {
    top: 7px;
  }
  .day {
    top: 20px;
  }
  .battery-hit {
    position: absolute;
    left: 4px;
    top: 54px;
    width: 148px;
  }
  .battery-hover {
    position: absolute;
    inset: 0;
    border-radius: 2px 2px 8px 8px;
    background: color-mix(in srgb, var(--sidebar-foreground) 8%, transparent);
    opacity: 0;
  }
  .low .battery-hover {
    background: color-mix(in srgb, var(--low) 8%, transparent);
  }
  .battery-hover.on {
    opacity: 1;
  }
  .track,
  .fill {
    position: absolute;
    left: 12px;
    top: 61px;
    height: 2px;
    border-radius: 1px;
    pointer-events: none;
  }
  .track {
    width: 132px;
    opacity: 0.2;
  }
  .badge {
    position: absolute;
    top: 56px;
    height: 13px;
    padding: 0 4px;
    border-radius: 7px;
    color: var(--on-status);
    font: 700 11px/13px var(--font-ui);
    pointer-events: none;
  }
  .banner {
    position: absolute;
    left: 12px;
    top: 71px;
    width: 132px;
    height: 32px;
    border-radius: 4px;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--low) 10%, transparent);
    color: var(--low);
    font: 500 13px/1 var(--font-ui);
    pointer-events: none;
  }
  .collapsed {
    position: absolute;
    inset: 0;
    width: 48px;
  }
  .c {
    position: absolute;
    left: 0;
    right: 0;
    text-align: center;
    font: 400 13px/1 var(--font-mono);
  }
  .divider {
    position: absolute;
    left: 16px;
    width: 16px;
    height: 1px;
    background: var(--sidebar-divider);
  }
  .glyph-box {
    position: absolute;
    left: 8px;
    top: 115px;
    width: 32px;
    height: 32px;
    border-radius: 8px;
    cursor: pointer;
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .glyph-box:hover {
    background: var(--sidebar-button-hover) !important;
  }
  .glyph {
    position: absolute;
    left: 8px;
    top: 8px;
    width: 16px;
    height: 16px;
  }
  .glyph > :global(*) {
    position: absolute;
  }
  .glyph-fill {
    left: 6px;
    bottom: 3px;
    width: 4px;
    background: currentColor;
    border-radius: 0.5px;
  }
  .bolt {
    left: 14px;
    top: 1px;
    width: 5px;
    height: 10px;
  }
</style>
