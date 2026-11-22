<!-- Pond Card.qml. Translucent themes: blurred wallpaper slice + tint + 1px outline;
     classic themes: solid sidebar background. -->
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
  :global([data-translucent="true"]) .card {
    background: var(--backdrop-blurred, none) 0 0 / var(--backdrop-size, cover) no-repeat fixed;
    border: 1px solid var(--sidebar-card-outline);
    /* Inset shadow = tint layer above the backdrop but below the content. */
    box-shadow: inset 0 0 0 400px var(--sidebar-card-fill);
    transition: box-shadow var(--hover-duration) var(--hover-easing);
  }
  :global([data-translucent="true"]) .card:hover {
    box-shadow: inset 0 0 0 400px var(--sidebar-card-hover-fill);
  }
</style>
