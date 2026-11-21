<!-- Pond settings/appearance/ThemeButton.qml: a 90 px disc; hovering or selecting
     grows, straightens and tints the theme's symbol and fills the disc. -->
<script lang="ts" module>
  export type ThemeDisc = {
    key: string;
    label: string;
    x: number;
    y: number;
    turn: number;
    hoverFill: string;
    hoverGlyph: string;
    activeFill: string;
    activeGlyph: string;
    labelColor?: string;
    gradient?: string;
    symbol: string;
  };
</script>

<script lang="ts">
  import Icon from "$lib/ui/Icon.svelte";

  let { theme, selected, onclick, onhover }: { theme: ThemeDisc; selected: boolean; onclick: () => void; onhover: (h: boolean) => void } = $props();
  let hovered = $state(false);
  const emphasis = $derived(hovered || selected ? 1 : 0);
  const glyph = $derived(selected ? theme.activeGlyph : hovered ? theme.hoverGlyph : "white");
</script>

<button
  class="disc"
  style:left="{theme.x}px"
  style:top="{theme.y}px"
  aria-label={theme.label}
  aria-pressed={selected}
  onpointerenter={() => {
    hovered = true;
    onhover(true);
  }}
  onpointerleave={() => {
    hovered = false;
    onhover(false);
  }}
  {onclick}
>
  <span class="layer rest" style:opacity={1 - emphasis}></span>
  <span
    class="layer"
    style:background={theme.gradient ?? theme.hoverFill}
    style:opacity={emphasis * (selected ? 0 : 1) * (theme.gradient ? 0.5 : 1)}
  ></span>
  <span class="layer" style:background={theme.gradient ?? theme.activeFill} style:opacity={selected ? 1 : 0}></span>
  <span
    class="symbol"
    style:color={glyph}
    style:rotate="{theme.turn * (1 - emphasis)}deg"
    style:scale={(40 + 12 * emphasis) / 52}
    style:opacity={0.6 + 0.4 * emphasis}
  >
    <Icon src={theme.symbol} width={52} height={52} />
  </span>
</button>

<style>
  .disc {
    position: absolute;
    width: 90px;
    height: 90px;
    border-radius: 45px;
    display: grid;
    place-items: center;
  }
  .layer {
    position: absolute;
    inset: 0;
    border-radius: 45px;
    transition: opacity 250ms cubic-bezier(0.65, 0, 0.35, 1);
  }
  .rest {
    background: rgb(255 255 255 / 0.1);
  }
  .symbol {
    position: relative;
    display: grid;
    transition:
      rotate 250ms cubic-bezier(0.65, 0, 0.35, 1),
      scale 250ms cubic-bezier(0.65, 0, 0.35, 1),
      opacity 250ms cubic-bezier(0.65, 0, 0.35, 1),
      color 250ms cubic-bezier(0.65, 0, 0.35, 1);
  }
</style>
