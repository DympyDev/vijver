<!-- Pond settings/CategoryButton.qml: a 264 px card with an illustration top-left and
     a serif title bottom-left; hover fades in the theme's hover gradient. -->
<script lang="ts">
  let {
    name,
    icon,
    box,
    size,
    revealed,
    onclick,
  }: { name: string; icon: string; box: [number, number]; size: [number, number]; revealed: boolean; onclick: () => void } = $props();
</script>

<button class="category" class:revealed aria-label={name} {onclick}>
  <span class="hover"></span>
  <span class="icon" style:width="{box[0]}px" style:height="{box[1]}px">
    <img src={icon} alt="" style:width="{size[0]}px" style:height="{size[1]}px" />
  </span>
  <span class="title">{name}</span>
</button>

<style>
  /* Pond's illustrations are white (and one two-tone); on light themes they're inverted. */
  :global([data-scheme="light"]) .icon img {
    filter: invert(0.9);
  }
  .category {
    position: absolute;
    width: 264px;
    height: 264px;
    border-radius: calc(var(--panel-radius, 8px) * 2);
    overflow: hidden;
    background: var(--menu-card);
    opacity: 0;
    scale: 0.86;
    transition:
      opacity 180ms cubic-bezier(0.33, 1, 0.68, 1),
      scale 180ms cubic-bezier(0.33, 1, 0.68, 1);
    pointer-events: none;
    text-align: left;
  }
  .category.revealed {
    opacity: 1;
    scale: 1;
    pointer-events: auto;
    transition-duration: 32ms;
  }
  /* Border above the hover fill. */
  .category::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 1px var(--menu-card-border);
    transition: box-shadow 250ms cubic-bezier(0.65, 0, 0.35, 1);
    pointer-events: none;
  }
  .category:hover::after {
    box-shadow: inset 0 0 0 1px var(--menu-card-hover-border);
  }
  /* The hover fill is the theme's gradient when it has one, else a flat colour. */
  .hover {
    position: absolute;
    inset: 0;
    background-color: var(--menu-card-hover);
    background-image: var(--menu-card-hover-gradient);
    opacity: 0;
    transition: opacity 250ms cubic-bezier(0.65, 0, 0.35, 1);
  }
  .category:hover .hover {
    opacity: 1;
  }
  .icon {
    position: absolute;
    left: 30px;
    top: 30px;
    display: grid;
    place-items: center;
  }
  .title {
    position: absolute;
    left: 30px;
    bottom: 26px;
    font: 400 32px/1 var(--font-title);
    letter-spacing: -0.64px;
    color: var(--text);
  }
</style>
