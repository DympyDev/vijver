<!-- A weather icon drawn from simple shapes in currentColor (24 × 24 units, scaled to
     `size`): sun or moon, cloud, and rain, snow, lightning or fog lines under it. -->
<script lang="ts">
  import { kindOf } from "./conditions";

  let { code, day = true, size = 24 }: { code: number; day?: boolean; size?: number } = $props();
  const kind = $derived(kindOf(code));
  const cloud = $derived(kind !== "clear");
  const celestial = $derived(kind === "clear" || kind === "partly");
  // A cloud shape: two bumps on a flat base.
  const CLOUD = "M7 18h10.5a3.5 3.5 0 0 0 .4-7 5 5 0 0 0-9.6-1.2A4 4 0 0 0 7 18z";
</script>

<svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" class="icon">
  {#if celestial}
    <g transform={kind === "partly" ? "translate(-3 -3) scale(0.8)" : undefined}>
      {#if day}
        <circle cx="12" cy="12" r="4.2" fill="var(--weather-sun, #FFD45C)" />
        {#each [0, 45, 90, 135, 180, 225, 270, 315] as a (a)}
          <line
            x1="12"
            y1="3.2"
            x2="12"
            y2="5.4"
            stroke="var(--weather-sun, #FFD45C)"
            stroke-width="1.6"
            stroke-linecap="round"
            transform="rotate({a} 12 12)"
          />
        {/each}
      {:else}
        <path d="M15.5 4.5a7.5 7.5 0 1 0 4 12.6A6 6 0 0 1 15.5 4.5z" fill="var(--weather-moon, #E6E9F5)" />
      {/if}
    </g>
  {/if}
  {#if cloud}
    <path d={CLOUD} transform={kind === "partly" ? "translate(2 1)" : undefined} fill="currentColor" opacity={kind === "cloudy" || kind === "fog" ? 0.9 : 0.8} />
  {/if}
  {#if kind === "rain" || kind === "drizzle"}
    {#each kind === "rain" ? [8, 12, 16] : [9, 15] as x (x)}
      <line x1={x} y1="19.5" x2={x - 1} y2="22" stroke="var(--weather-rain, #7CC4FF)" stroke-width="1.6" stroke-linecap="round" />
    {/each}
  {:else if kind === "snow"}
    {#each [8, 12, 16] as x (x)}
      <circle cx={x} cy="21" r="1.1" fill="var(--weather-snow, #F2F6FF)" />
    {/each}
  {:else if kind === "storm"}
    <path d="M12.5 17.5 10 21h2.5l-1.5 2.8 4-4.3h-2.6l1.6-2z" fill="var(--weather-sun, #FFD45C)" />
  {:else if kind === "fog"}
    {#each [20, 22.5] as y (y)}
      <line x1="6" y1={y} x2="18" y2={y} stroke="currentColor" stroke-width="1.4" stroke-linecap="round" opacity="0.6" />
    {/each}
  {/if}
</svg>

<style>
  .icon {
    display: block;
    flex: none;
    overflow: visible;
  }
</style>
