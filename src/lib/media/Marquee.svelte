<!-- Pond media/MarqueeText.qml: overflowing text gets an edge fade, and scrolls in a
     seamless loop only while playing (22 px/s, 900 ms start delay, 24 px gap). -->
<script lang="ts">
  let { text, playing = false, dim = false }: { text: string; playing?: boolean; dim?: boolean } = $props();

  let box = $state(0);
  let inner = $state(0);
  const overflowing = $derived(inner > box + 0.5);
  const cycle = $derived(inner + 24);
  const duration = $derived(Math.max(3200, Math.round((cycle / 22) * 1000)));
</script>

<div class="marquee" class:dim class:fade={overflowing} bind:clientWidth={box}>
  <div
    class="track"
    class:run={overflowing && playing}
    style:--cycle="{cycle}px"
    style:--duration="{duration}ms"
  >
    <span bind:clientWidth={inner}>{text}</span>
    {#if overflowing}<span aria-hidden="true">{text}</span>{/if}
  </div>
</div>

<style>
  .marquee {
    height: 19px;
    overflow: hidden;
    font-size: 13px;
    line-height: 19px;
    white-space: nowrap;
  }
  .dim {
    color: color-mix(in srgb, var(--sidebar-foreground) 50%, transparent);
    font-weight: 400;
  }
  .fade {
    mask-image: linear-gradient(90deg, #000 calc(100% - 10px), transparent);
  }
  .track {
    display: inline-flex;
    gap: 24px;
  }
  .run {
    animation: scroll var(--duration) linear 900ms infinite;
  }
  @keyframes scroll {
    to {
      transform: translateX(calc(-1 * var(--cycle)));
    }
  }
</style>
