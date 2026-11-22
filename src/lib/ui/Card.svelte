<!-- Pond Card.qml. Glass themes: the theme's card colour at its own opacity over
     whatever is behind the sidebar (or, with card-backdrop "wallpaper", over the blurred
     wallpaper from backdrop.svelte.ts), a sheen and a 1px outline; solid themes: the
     solid sidebar background. Every card is a shape of the sidebar's window region
     (data-region, see Sidebar.svelte). -->
<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    width,
    height,
    radius = 16,
    clip = true,
    shrink = false,
    onclick,
    onhover,
    children,
  }: {
    width: number;
    height?: number;
    radius?: number;
    clip?: boolean;
    /** Let this card give up height when the stack runs out of room (Pond's maximumHeight). */
    shrink?: boolean;
    onclick?: (e: MouseEvent) => void;
    onhover?: (hovered: boolean) => void;
    children?: Snippet;
  } = $props();
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="card"
  data-region
  class:clip
  class:shrink
  {onclick}
  onpointerenter={() => onhover?.(true)}
  onpointerleave={() => onhover?.(false)}
  style:width="{width}px"
  style:height={height === undefined ? undefined : `${height}px`}
  style:border-radius="calc({radius} / 16 * var(--card-radius, 16px))"
>
  {@render children?.()}
</div>

<style>
  .card {
    position: relative;
    flex: none;
    background: var(--sidebar-background);
  }
  .clip {
    overflow: hidden;
  }
  .shrink {
    flex-shrink: 1;
    min-height: 64px;
  }
  /* --card-tint is a registered colour (base.css), so hover can fade it. */
  :global([data-translucent="true"]) .card {
    --card-tint: var(--sidebar-card-fill);
    background:
      linear-gradient(150deg, rgb(255 255 255 / calc(var(--card-sheen, 0) * 0.16)), transparent 45%),
      linear-gradient(var(--card-tint), var(--card-tint)),
      var(--backdrop-blurred, none) 0 0 / var(--backdrop-size, cover) no-repeat fixed;
    border: 1px solid var(--sidebar-card-outline);
    transition: --card-tint var(--hover-duration) var(--hover-easing);
  }
  :global([data-translucent="true"]) .card:hover {
    --card-tint: var(--sidebar-card-hover-fill);
  }
</style>
