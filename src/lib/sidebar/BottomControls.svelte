<!-- Port of Pond's BottomControls.qml: Wi-Fi, Sound, Settings and Collapse. Expanded it's a
     156x48 row; collapsing first shrinks the width (the row slides left and fades),
     then grows the height while the buttons reappear as a 48x168 column. The volume
     slider's extra height opens over whatever is above (bottom-stack widgets) instead
     of pushing it up, so hovering Sound doesn't move the layout. -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import Slider from "$lib/ui/Slider.svelte";
  import { theme } from "$lib/services";
  import { clamp01, collapseHeight, collapseWidth, lerp } from "$lib/motion";
  import { Tween } from "svelte/motion";
  import wifiIcon from "../../assets/pond/wifi.svg";
  import soundIcon from "../../assets/pond/sound.svg";
  import settingsIcon from "../../assets/pond/settings.svg";
  import collapseIcon from "../../assets/pond/navigation/collapse.svg";

  let {
    progress,
    networkIcon,
    selected = {},
    onWifi,
    onSound,
    onSettings,
    onCollapse,
    volume,
    volumeFeedback = false,
    onVolume,
  }: {
    progress: number;
    /** Connection-state glyph for the first button (Pond: wifi/State.qml statusIcon). */
    networkIcon?: { src: string; w: number; h: number };
    selected?: { wifi?: boolean; sound?: boolean; settings?: boolean };
    onWifi?: () => void;
    onSound?: () => void;
    onSettings?: () => void;
    onCollapse?: () => void;
    /** Output volume for the compact slider (Pond reveals it over the row). */
    volume?: { value: number; muted: boolean };
    /** Volume just changed from outside (keys, other apps): reveal the slider briefly. */
    volumeFeedback?: boolean;
    onVolume?: (v: number) => void;
  } = $props();

  let hovered = $state(-1);
  let sliderHovered = $state(false);

  // Pond soundSliderRequested: hovering Sound (or the revealed slider), or keyboard
  // volume feedback, while expanded and no panel of this row is open.
  const soundRequested = $derived(
    !!volume && !selected.sound && !selected.wifi && progress <= 0.001 && (hovered === 1 || sliderHovered || volumeFeedback),
  );
  // Content fades at once; the taller shell is held 76 ms before shrinking (Pond's
  // staged exit, so moving between Sound and the slider doesn't bounce).
  let heightRetained = $state(false);
  let exitTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    if (soundRequested) {
      clearTimeout(exitTimer);
      heightRetained = true;
    } else {
      exitTimer = setTimeout(() => (heightRetained = false), 76);
    }
  });
  const reveal = new Tween(48, { duration: 120, easing: (t) => 1 - (1 - t) ** 3 });
  $effect(() => {
    reveal.target = heightRetained ? 80 : 48;
  });

  const wp = $derived(collapseWidth(progress));
  const hp = $derived(collapseHeight(progress));
  const width = $derived(lerp(156, 48, wp));
  const height = $derived(lerp(reveal.current, 168, hp));
  // The height the row takes in the layout: without the slider's reveal.
  const slotHeight = $derived(lerp(48, 168, hp));
  const collapsed = $derived(progress >= 0.56);
  const translucent = $derived(theme.value?.translucent ?? true);

  const slots = $derived([
    { name: "Wi-Fi", icon: networkIcon?.src ?? wifiIcon, w: networkIcon?.w ?? 13.9972, h: networkIcon?.h ?? 10.2141 },
    { name: "Sound", icon: soundIcon, w: 14, h: 14 },
    { name: "Settings", icon: settingsIcon, w: 13.6667, h: 11.9167 },
    { name: "Collapse", icon: "", w: 10.1572, h: 12.3327 },
  ]);

  // Indices 0-3: the horizontal row. 4-6: the vertical column (slots 0-2); the collapse
  // button (3) is shared and slides from the row's end to the column's foot.
  const buttons = $derived(
    Array.from({ length: 7 }, (_, index) => {
      const vertical = index > 3;
      const slot = vertical ? index - 4 : index;
      const x = vertical ? 4 : [4, 42, 78, 114][slot] - 110 * wp;
      const y = vertical ? height - 44 - (3 - slot) * 40 : height - 44;
      const opacity = !vertical && slot === 3 ? 1 : vertical ? (collapsed ? clamp01((y + 8) / 12) : 0) : clamp01((x + 8) / 12);
      const w = vertical ? 40 : lerp(slot === 0 || slot === 3 ? 38 : 36, 40, wp);
      const radii = [
        slot === 0 ? 12 : 4,
        slot === 0 ? lerp(4, 12, progress) : slot === 3 ? lerp(12, 4, progress) : 4,
        slot === 3 ? 12 : 4,
        slot === 0 ? lerp(12, 4, progress) : slot === 3 ? lerp(4, 12, progress) : 4,
      ];
      return { index, slot, x, y, w, opacity, radii };
    }),
  );

  function isSelected(slot: number) {
    return (slot === 0 && selected.wifi) || (slot === 1 && selected.sound) || (slot === 2 && selected.settings);
  }

  function click(slot: number) {
    [onWifi, onSound, onSettings, onCollapse][slot]?.();
  }
</script>

<div class="slot" style:width="{width}px" style:height="{slotHeight}px">
  <div class="float">
    <Card {width} {height} radius={translucent ? lerp(12, 16, hp) : 16} clip={false}>
      {#if volume}
        <div
          class="compact-slider"
          role="group"
          style:opacity={soundRequested ? 1 : 0}
          style:pointer-events={soundRequested ? "auto" : "none"}
          onpointerenter={() => (sliderHovered = true)}
          onpointerleave={() => (sliderHovered = false)}
        >
          <Slider value={volume.value} muted={volume.muted} width={132} trackColor="var(--sidebar-slider-track)" oninput={onVolume} />
        </div>
      {/if}
      {#each buttons as b (b.index)}
        {#if b.opacity > 0.001}
          {@const on = isSelected(b.slot)}
          {@const glyph = hovered === b.index || on || (b.slot === 1 && volumeFeedback) || (translucent && !soundRequested) ? 1 : 0.6}
          <button
            class="btn"
            class:selected={on}
            style:left="{b.x}px"
            style:top="{b.y}px"
            style:width="{b.w}px"
            style:opacity={b.opacity}
            style:pointer-events={b.opacity > 0.5 ? "auto" : "none"}
            style:border-radius={b.radii.map((r) => `calc(${r} / 16 * var(--card-radius, 16px))`).join(" ")}
            aria-label={b.slot === 3 ? (progress < 0.5 ? "Collapse sidebar" : "Expand sidebar") : slots[b.slot].name}
            title={b.slot === 3 ? (progress < 0.5 ? "Collapse sidebar" : "Expand sidebar") : slots[b.slot].name}
            onpointerenter={() => (hovered = b.index)}
            onpointerleave={() => hovered === b.index && (hovered = -1)}
            onclick={() => click(b.slot)}
          >
            {#if b.slot === 3}
              <span class="stack">
                <Icon src={collapseIcon} width={10.1572} height={12.3327} rotate={90} opacity={glyph * (progress >= 0.5 ? 0 : 1)} />
                <Icon src={collapseIcon} width={10.1572} height={12.3327} rotate={-90} opacity={glyph * (progress >= 0.5 ? 1 : 0)} />
              </span>
            {:else}
              <Icon src={slots[b.slot].icon} width={slots[b.slot].w} height={slots[b.slot].h} opacity={glyph} />
            {/if}
          </button>
        {/if}
      {/each}
    </Card>
  </div>
</div>

<style>
  .slot {
    position: relative;
    flex: none;
  }
  /* Anchored to the slot's foot, so the reveal grows upward over the widget above (and
     paints over it, coming later in the page). */
  .float {
    position: absolute;
    left: 0;
    bottom: 0;
  }
  .compact-slider {
    position: absolute;
    left: 12px;
    top: 4px;
    z-index: 2;
    transition: opacity var(--hover-duration) var(--hover-easing);
  }
  .btn {
    position: absolute;
    height: 40px;
    display: grid;
    place-items: center;
    color: var(--text);
    background: var(--sidebar-button-rest);
    transition: background-color var(--hover-duration) var(--hover-easing);
  }
  .btn:hover {
    background: var(--sidebar-button-hover);
  }
  .btn.selected {
    background: var(--sidebar-button-selected);
  }
  .stack {
    display: grid;
  }
  .stack > :global(*) {
    grid-area: 1 / 1;
  }
</style>
