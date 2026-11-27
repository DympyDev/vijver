<!-- Pond Slider.qml: 12 px track, filled to a 26 px handle that shows the value; while
     hovering/dragging the handle a bubble shows the value instead. Muted: hollow track,
     thin fill and a mute glyph in the handle. External updates resume after a drag. -->
<script lang="ts">
  import Icon from "./Icon.svelte";
  import muteIcon from "../../assets/pond/volume-mute.svg";

  let {
    value,
    muted = false,
    disabled = false,
    readonly = false,
    width = 276,
    trackColor = "var(--slider-track)",
    oninput,
  }: { value: number; muted?: boolean; disabled?: boolean; readonly?: boolean; width?: number; trackColor?: string; oninput?: (v: number) => void } = $props();

  let el: HTMLDivElement;
  let dragging = $state(false);
  let dragValue = $state(0);
  let handleHover = $state(false);
  const shown = $derived(Math.max(0, Math.min(1, dragging ? dragValue : value)));
  const avail = $derived(width - 2);
  const centre = $derived(1 + shown * avail);
  const size = $derived(dragging ? 20 : 26);

  function at(e: PointerEvent) {
    const r = el.getBoundingClientRect();
    return Math.max(0, Math.min(1, (e.clientX - r.left - 1) / avail));
  }
  let pending: number | null = null;
  function emit(v: number) {
    // Coalesce to one update per frame: Core Audio fires a callback per change.
    const first = pending === null;
    pending = v;
    if (first)
      requestAnimationFrame(() => {
        if (pending !== null) oninput?.(pending);
        pending = null;
      });
  }
  function down(e: PointerEvent) {
    if (disabled) return;
    el.setPointerCapture(e.pointerId);
    dragging = true;
    dragValue = at(e);
    emit(dragValue);
  }
  function move(e: PointerEvent) {
    const r = el.getBoundingClientRect();
    const x = e.clientX - r.left, y = e.clientY - r.top;
    handleHover = Math.abs(x - centre) <= 13 && y >= 3 && y <= 31;
    if (!dragging) return;
    dragValue = at(e);
    emit(dragValue);
  }
  function up() {
    dragging = false;
  }
</script>

<div
  class="slider"
  class:muted
  class:disabled
  class:readonly
  role="slider"
  tabindex="-1"
  aria-valuemin={0}
  aria-valuemax={100}
  aria-valuenow={Math.round(shown * 100)}
  style:width="{width}px"
  bind:this={el}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  onpointerleave={() => (handleHover = false)}
>
  <span class="track" style:background={muted ? "transparent" : trackColor}></span>
  <span class="fill" style:width="{Math.max(0, centre - (muted ? 5 : 1))}px"></span>
  <span
    class="handle"
    class:hover={handleHover && !dragging}
    class:pressed={dragging}
    style:left="{centre - size / 2}px"
    style:top="{dragging ? 8 : 5}px"
    style:width="{size}px"
    style:height="{size}px"
  >
    {#if muted}
      <Icon src={muteIcon} width={16} height={16} />
    {:else if !handleHover && !dragging}
      <span class="inline">{Math.round(shown * 100)}</span>
    {/if}
  </span>
  <span class="bubble" class:on={handleHover || dragging} data-region={handleHover || dragging ? "" : undefined} style:left="{centre - 13}px">{Math.round(shown * 100)}</span>
</div>

<style>
  .slider {
    position: relative;
    height: 32px;
    touch-action: none;
  }
  .disabled {
    opacity: 0.4;
    pointer-events: none;
  }
  .readonly {
    pointer-events: none;
  }
  .track {
    position: absolute;
    left: 0;
    right: 0;
    top: 12px;
    height: 12px;
    border-radius: calc(var(--control-roundness, 1) * 6px);
  }
  .muted .track {
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--panel-text) 20%, transparent);
  }
  .fill {
    position: absolute;
    left: 1px;
    top: 13px;
    height: 10px;
    border-radius: calc(var(--control-roundness, 1) * 5px);
    background: var(--slider-fill);
  }
  .muted .fill {
    left: 5px;
    top: 17px;
    height: 2px;
    background: color-mix(in srgb, var(--panel-text) 20%, transparent);
  }
  .handle {
    position: absolute;
    border-radius: calc(var(--control-roundness, 1) * 50%);
    display: grid;
    place-items: center;
    background: var(--slider-fill);
    box-shadow: inset 0 0 0 1px var(--border);
    color: var(--text);
    transition:
      width var(--hover-duration) var(--hover-easing),
      height var(--hover-duration) var(--hover-easing),
      top var(--hover-duration) var(--hover-easing);
  }
  .handle.hover {
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .handle.pressed {
    background: var(--accent);
  }
  .muted .handle {
    background: color-mix(in srgb, var(--panel-text) 10%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--panel-text) 50%, transparent);
  }
  .inline {
    margin-top: 1px;
    font: 500 13px/1 var(--font-ui);
    color: var(--surface);
  }
  .bubble {
    position: absolute;
    top: -19px;
    width: 26px;
    height: 22px;
    border-radius: 4px;
    display: grid;
    place-items: center;
    background: var(--slider-bubble);
    color: var(--slider-bubble-text);
    font: 500 13px/1 var(--font-ui);
    box-shadow: 0 9px 10px rgb(0 0 0 / 0.15);
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--hover-duration) var(--hover-easing);
  }
  .bubble.on {
    opacity: 1;
  }
</style>
