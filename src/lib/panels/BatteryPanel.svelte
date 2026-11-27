<!-- Port of Pond's battery/Card.qml: level, charge state, rate and time estimate, a
     charge bar, and the Eco / Balanced / Performance switch (Windows power modes). -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { battery } from "$lib/services";
  import Icon from "$lib/ui/Icon.svelte";
  import bolt from "../../assets/pond/battery/bolt.svg";
  import plus from "../../assets/pond/battery/plus.svg";
  import eco from "../../assets/pond/battery/eco.svg";
  import ecoActive from "../../assets/pond/battery/eco-active.svg";
  import balanced from "../../assets/pond/battery/balanced.svg";
  import balancedActive from "../../assets/pond/battery/balanced-active.svg";
  import performance from "../../assets/pond/battery/performance.svg";
  import performanceActive from "../../assets/pond/battery/performance-active.svg";

  const b = $derived(battery.value);
  const level = $derived(Math.round(b?.percentage ?? 0));
  const charging = $derived(b?.status === "charging");

  const profiles = [
    { id: "eco" as const, name: "Eco", icon: eco, active: ecoActive, accent: "var(--power-eco)" },
    { id: "balanced" as const, name: "Balanced", icon: balanced, active: balancedActive, accent: "var(--power-balanced)" },
    { id: "performance" as const, name: "Performance", icon: performance, active: performanceActive, accent: "var(--power-performance)" },
  ];
  let hovered = $state<string | null>(null);
  const selectedName = $derived(profiles.find((p) => p.id === b?.profile)?.name ?? "");

  function duration(seconds: number) {
    const minutes = Math.round(seconds / 60);
    const hours = Math.floor(minutes / 60);
    return hours > 0 ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
  }
  const remaining = $derived(
    charging
      ? b?.timeToFull ? `${duration(b.timeToFull)} to full` : ""
      : b?.timeToEmpty && !b?.charging ? `${duration(b.timeToEmpty)} left` : "",
  );
  const rate = $derived(b && Math.abs(b.rateWatts) >= 0.5 ? `${Math.round(Math.abs(b.rateWatts))}W` : "");
</script>

<div class="battery">
  <span class="label" style:left="20px" style:top="18px" style:opacity="0.7">Battery</span>
  {#if b?.charging}
    <span class="status">
      <Icon src={bolt} width={6} height={12} />
      {charging ? "Charging" : "Charged"}
    </span>
  {/if}
  <span class="level">{level}%</span>
  {#if charging || !b?.charging}
    <span class="meta">
      {#if rate}
        <span class="rate" class:charging>
          {#if charging}<Icon src={plus} width={9} height={9} />{/if}{rate}
        </span>
      {/if}
      {#if remaining}<span class="remaining">{remaining}</span>{/if}
    </span>
  {/if}
  <span class="bar"><span class="fill" class:charging={b?.charging} style:width="{level}%"></span></span>

  <span class="label" style:left="20px" style:top="134px" style:opacity="0.7">Power mode</span>
  <span class="label right" style:top="134px">{hovered ?? selectedName}</span>
  {#each profiles as p, i}
    {@const selected = b?.profile === p.id}
    <button
      class="profile"
      class:selected
      style:left="{20 + i * 82}px"
      style:--accent-tint={p.accent}
      aria-label={p.name}
      aria-pressed={selected}
      onpointerenter={() => (hovered = p.name)}
      onpointerleave={() => hovered === p.name && (hovered = null)}
      onclick={() => call("power_set_profile", { name: p.id }).catch(console.warn)}
    >
      <span class="mode-icon" style:color={selected ? p.accent : undefined}>
        <Icon src={selected ? p.active : p.icon} width={20} height={20} opacity={selected || hovered === p.name ? 1 : 0.6} />
      </span>
    </button>
  {/each}
</div>

<style>
  .battery {
    position: relative;
    width: 280px;
    height: 217px;
    color: var(--sidebar-foreground);
  }
  .label {
    position: absolute;
    font: 500 13px/1 var(--font-ui);
  }
  .right {
    right: 20px;
  }
  .status {
    position: absolute;
    right: 20px;
    top: 18px;
    display: flex;
    gap: 7px;
    align-items: center;
    color: var(--battery-charging);
    font: 500 13px/1 var(--font-ui);
  }
  .level {
    position: absolute;
    left: 20px;
    top: 44px;
    font: 400 39px/1 var(--font-title);
    letter-spacing: -1.17px;
  }
  .meta {
    position: absolute;
    right: 26px;
    top: 51px;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 6px;
    font: 500 13px/1 var(--font-ui);
  }
  .rate {
    display: flex;
    align-items: center;
    gap: 2px;
    opacity: 0.4;
  }
  .rate.charging {
    color: var(--battery-charging);
    opacity: 1;
  }
  .remaining {
    opacity: 0.7;
  }
  .bar {
    position: absolute;
    left: 20px;
    top: 96px;
    width: 240px;
    height: 20px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--panel-text) 10%, transparent);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    border-radius: 6px;
    background: var(--sidebar-foreground);
  }
  .fill.charging {
    background: linear-gradient(90deg, color-mix(in srgb, var(--battery-charging) 0%, transparent) 0%, var(--battery-charging) 48.1%);
  }
  .profile {
    position: absolute;
    top: 157px;
    width: 76px;
    height: 40px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--panel-text) 8%, transparent);
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .profile:hover {
    background: color-mix(in srgb, var(--panel-text) 12%, transparent);
  }
  .mode-icon {
    display: grid;
  }
  .profile.selected {
    background: color-mix(in srgb, var(--accent-tint) 10%, transparent);
  }
</style>
