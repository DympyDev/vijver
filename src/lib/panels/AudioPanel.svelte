<!-- Port of Pond's audio/Devices.qml: Output / Input tabs, a volume slider for the
     default device, and the device list (click to make it the default). -->
<script lang="ts">
  import Slider from "$lib/ui/Slider.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import { call } from "$lib/bridge";
  import { audio } from "$lib/services";
  import checkIcon from "../../assets/pond/check.svg";

  let tab = $state<"output" | "input">("output");
  const ep = $derived(audio.value?.[tab]);
  const devices = $derived(ep?.devices ?? []);
  const rows = $derived(Math.max(1, Math.min(4, devices.length)));

  const tabs = [
    { id: "output" as const, label: "Output", x: 16, w: 75 },
    { id: "input" as const, label: "Input", x: 91, w: 65 },
  ];
</script>

<div class="audio" style:height="{114 + rows * 40}px">
  {#each tabs as t}
    <button class="tab" class:on={tab === t.id} style:left="{t.x}px" style:width="{t.w}px" onclick={() => (tab = t.id)}>
      {t.label}
    </button>
  {/each}
  <div class="slider">
    <Slider
      value={ep?.volume ?? 0}
      muted={tab === "output" && !!ep?.muted}
      disabled={!ep?.available}
      trackColor="var(--drawer-slider-track)"
      oninput={(volume) => call("audio_set_volume", { kind: tab, volume }).catch(console.warn)}
    />
  </div>
  <span class="divider"></span>
  <div class="list">
    {#each devices as d (d.id)}
      {@const selected = d.id === ep?.defaultId}
      <button class="row" onclick={() => !selected && call("audio_set_default", { id: d.id }).catch(console.warn)}>
        <span class="name">{d.name}</span>
        <span class="radio" class:on={selected}>
          {#if selected}<Icon src={checkIcon} width={12} height={12} />{/if}
        </span>
      </button>
    {:else}
      <p class="empty">{tab === "output" ? "No output devices" : "No input devices"}</p>
    {/each}
  </div>
</div>

<style>
  .audio {
    position: relative;
    width: 316px;
  }
  .tab {
    position: absolute;
    top: 12px;
    height: 40px;
    padding-left: 4px;
    font: 400 20px/40px var(--font-title);
    color: var(--text);
    opacity: 0.3;
    transition: opacity var(--hover-duration) var(--hover-easing);
  }
  .tab:hover {
    opacity: 0.6;
  }
  .tab.on {
    opacity: 1;
  }
  .slider {
    position: absolute;
    left: 20px;
    top: 55px;
  }
  .divider {
    position: absolute;
    left: 20px;
    top: 97px;
    width: 276px;
    height: 1px;
    background: var(--outline);
  }
  .list {
    position: absolute;
    left: 8px;
    top: 98px;
    bottom: 0;
    width: 300px;
    padding: 8px 0;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .row {
    position: relative;
    display: block;
    width: 300px;
    height: 40px;
    border-radius: 12px;
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .row:hover {
    background: var(--drawer-row-hover);
  }
  .name {
    position: absolute;
    left: 12px;
    top: 0;
    width: 244px;
    line-height: 40px;
    font: 500 13px/40px var(--font-ui);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .radio {
    position: absolute;
    left: 272px;
    top: 12px;
    width: 16px;
    height: 16px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    box-shadow: inset 0 0 0 1px var(--text);
    opacity: 0.3;
    color: var(--surface);
  }
  .radio.on {
    background: var(--text);
    box-shadow: none;
    opacity: 1;
  }
  .empty {
    margin: 8px 12px;
    font: 500 13px/24px var(--font-ui);
    color: var(--text);
    opacity: 0.5;
  }
</style>
