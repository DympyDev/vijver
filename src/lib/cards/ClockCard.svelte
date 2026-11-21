<!-- Phase 1 clock: time + date, collapsing to stacked hours/minutes. The full port of
     Pond's calendar/Clock.qml (battery chip, calendar popup) is Phase 2. -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import { cardWidth, collapseHeight, lerp, ramp } from "$lib/motion";

  let { progress }: { progress: number } = $props();

  let now = $state(new Date());
  $effect(() => {
    let timer: number;
    const tick = () => {
      now = new Date();
      timer = setTimeout(tick, 1000 - (Date.now() % 1000) + 5);
    };
    tick();
    return () => clearTimeout(timer);
  });

  const hh = $derived(now.getHours().toString().padStart(2, "0"));
  const mm = $derived(now.getMinutes().toString().padStart(2, "0"));
  const date = $derived(now.toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" }));
  const height = $derived(lerp(58, 70, collapseHeight(progress)));
</script>

<Card width={cardWidth(progress)} {height}>
  <div class="expanded" style:opacity={1 - ramp(progress, 0, 0.3)}>
    <span class="time">{hh}:{mm}</span>
    <span class="date">{date}</span>
  </div>
  <div class="collapsed" style:opacity={ramp(progress, 0.56, 0.85)}>
    <span>{hh}</span>
    <span>{mm}</span>
  </div>
</Card>

<style>
  .expanded,
  .collapsed {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    pointer-events: none;
  }
  .expanded {
    padding: 0 var(--sidebar-row-horizontal-padding);
    width: 156px;
  }
  .time {
    font-family: var(--font-mono);
    font-size: 20px;
    font-weight: 500;
    line-height: 1.1;
    letter-spacing: -0.02em;
  }
  .date {
    font-size: 12px;
    opacity: 0.6;
    white-space: nowrap;
  }
  .collapsed {
    align-items: center;
    font-family: var(--font-mono);
    font-size: 15px;
    font-weight: 500;
    line-height: 1.15;
  }
</style>
