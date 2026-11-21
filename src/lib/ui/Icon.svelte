<!-- Pond's SVG glyphs are white shapes; drawing them as a mask lets themes colour them. -->
<script lang="ts">
  let {
    src,
    width = 14,
    height = 14,
    opacity = 1,
    rotate = 0,
  }: { src: string; width?: number; height?: number; opacity?: number; rotate?: number } = $props();
</script>

<span
  class="icon"
  style:--src={`url("${src}")`}
  style:width="{width}px"
  style:height="{height}px"
  style:opacity
  style:rotate="{rotate}deg"
></span>

<style>
  .icon {
    display: block;
    flex: none;
    background: currentColor;
    mask: var(--src) center / contain no-repeat;
    transition: opacity var(--hover-duration) var(--hover-easing);
  }
</style>
