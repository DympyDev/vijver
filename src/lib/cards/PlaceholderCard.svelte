<!-- Stand-in for a card whose integration lands in a later phase. Same footprint as the
     real card so the sidebar layout and collapse motion can be judged now. -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import { cardWidth, collapseHeight, lerp, ramp } from "$lib/motion";

  let {
    progress,
    label,
    note,
    height,
    collapsedHeight = height,
  }: { progress: number; label: string; note: string; height: number; collapsedHeight?: number } = $props();
</script>

<Card width={cardWidth(progress)} height={lerp(height, collapsedHeight, collapseHeight(progress))}>
  <div class="text" style:opacity={1 - ramp(progress, 0, 0.3)}>
    <span class="label">{label}</span>
    <span class="note">{note}</span>
  </div>
  <div class="dot" style:opacity={ramp(progress, 0.56, 0.85)}></div>
</Card>

<style>
  .text {
    position: absolute;
    inset: 0;
    width: 156px;
    padding: 12px var(--sidebar-row-horizontal-padding);
    display: flex;
    flex-direction: column;
    gap: 2px;
    pointer-events: none;
  }
  .label {
    font-weight: 500;
  }
  .note {
    font-size: 11px;
    opacity: 0.5;
  }
  .dot {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 4px;
    height: 4px;
    margin: -2px 0 0 -2px;
    border-radius: 2px;
    background: var(--workspace-placeholder-color);
  }
</style>
