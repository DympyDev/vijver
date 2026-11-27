<!-- Pond battery/ProfileSelector.qml: the power-mode switch at the overlay's right
     edge; hovering a mode shows its name to the left. Hidden without power modes. -->
<script lang="ts">
  import { call } from "$lib/bridge";
  import { battery } from "$lib/services";
  import Icon from "$lib/ui/Icon.svelte";
  import eco from "../../assets/pond/battery/eco.svg";
  import ecoActive from "../../assets/pond/battery/eco-active.svg";
  import balanced from "../../assets/pond/battery/balanced.svg";
  import balancedActive from "../../assets/pond/battery/balanced-active.svg";
  import performance from "../../assets/pond/battery/performance.svg";
  import performanceActive from "../../assets/pond/battery/performance-active.svg";

  const profiles = [
    { id: "eco" as const, name: "Eco", icon: eco, active: ecoActive, accent: "var(--power-eco)" },
    { id: "balanced" as const, name: "Balanced", icon: balanced, active: balancedActive, accent: "var(--power-balanced)" },
    { id: "performance" as const, name: "Performance", icon: performance, active: performanceActive, accent: "var(--power-performance)" },
  ];
  let hovered = $state<string | null>(null);
  const current = $derived(battery.value?.profile ?? null);
</script>

{#if current}
  <div class="selector">
    <span class="tab"></span>
    <div class="body">
      {#each profiles as p (p.id)}
        {@const selected = current === p.id}
        {@const lit = selected || hovered === p.id}
        <button
          class="mode"
          aria-label={p.name}
          aria-pressed={selected}
          style:background={selected ? `color-mix(in srgb, ${p.accent} 10%, transparent)` : hovered === p.id ? "var(--row-hover)" : "transparent"}
          onpointerenter={() => (hovered = p.id)}
          onpointerleave={() => hovered === p.id && (hovered = null)}
          onclick={() => call("power_set_profile", { name: p.id }).catch(console.warn)}
        >
          <span class="mode-icon" style:color={lit ? p.accent : undefined}>
            <Icon src={lit ? p.active : p.icon} width={20} height={20} opacity={lit ? 1 : 0.5} />
          </span>
          <span class="name" style:color={p.accent} style:opacity={hovered === p.id ? 0.7 : 0}>{p.name}</span>
        </button>
      {/each}
    </div>
  </div>
{/if}

<style>
  .mode-icon {
    display: grid;
  }
  .selector {
    position: relative;
    width: 56px;
    height: 143px;
  }
  .tab {
    position: absolute;
    left: 20px;
    top: 0;
    width: 16px;
    height: 5px;
    border-radius: 2px 2px 0 0;
    background: var(--menu-control);
  }
  .body {
    position: absolute;
    top: 7px;
    width: 56px;
    height: 136px;
    border-radius: 12px;
    background: var(--menu-control);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
  }
  .mode {
    position: relative;
    width: 40px;
    height: 40px;
    border-radius: 20px;
    display: grid;
    place-items: center;
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .name {
    position: absolute;
    right: 56px;
    white-space: nowrap;
    font: 400 20px/1 var(--font-title);
    pointer-events: none;
    transition: opacity var(--hover-duration) var(--hover-easing);
  }
</style>
