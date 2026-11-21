<!-- Port of Pond's media/Player.qml: art + two marquee lines; hovering reveals the
     controls (expanded: a row under the text, collapsed: a column under the art).
     Hidden while nothing has played for 10 minutes. -->
<script lang="ts">
  import Card from "$lib/ui/Card.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import Marquee from "$lib/media/Marquee.svelte";
  import { call } from "$lib/bridge";
  import { media } from "$lib/services";
  import { collapseHeight, collapseWidth, lerp } from "$lib/motion";
  import { Tween } from "svelte/motion";
  import prevIcon from "../../assets/pond/media/previous.svg";
  import prevHoverIcon from "../../assets/pond/media/previous-hover.svg";
  import nextIcon from "../../assets/pond/media/next.svg";
  import nextHoverIcon from "../../assets/pond/media/next-hover.svg";
  import playIcon from "../../assets/pond/media/play.svg";
  import playHoverIcon from "../../assets/pond/media/play-hover.svg";
  import pauseIcon from "../../assets/pond/media/pause.svg";

  let { progress }: { progress: number } = $props();

  const m = $derived(media.value);
  const wp = $derived(collapseWidth(progress));
  const hp = $derived(collapseHeight(progress));

  let hovered = $state(false);
  const revealed = $derived(!!m?.visible && hovered);

  // Pond animates the reveal height with Motion (180 ms) in each layout.
  const reveal = new Tween(0, { duration: 180, easing: (t) => 1 - (1 - t) ** 3 });
  $effect(() => {
    reveal.target = revealed ? 1 : 0;
  });
  const height = $derived(lerp(lerp(64, 92, reveal.current), lerp(48, 116, reveal.current), hp));

  let art = $state<string | null>(null);
  $effect(() => {
    const key = m?.artKey;
    if (!key) return void (art = null);
    call<string | null>("media_art", { key }).then((url) => (art = url));
  });

  const title = $derived(m?.title || m?.app || "Unknown track");
  const artX = $derived(lerp(12, 8, wp));
  const artY = $derived(lerp(12, 8, hp));
  const artSize = $derived(lerp(40, 32, wp));

  const controls = $derived([
    { icon: prevIcon, hover: prevHoverIcon, ok: !!m?.canPrevious, run: () => call("media_previous"), rest: 1 },
    {
      icon: m?.playing ? pauseIcon : playIcon,
      hover: m?.playing ? pauseIcon : playHoverIcon,
      ok: !!m?.canPlayPause,
      run: () => call("media_play_pause"),
      rest: m?.playing ? 0.5 : 1,
    },
    { icon: nextIcon, hover: nextHoverIcon, ok: !!m?.canNext, run: () => call("media_next"), rest: 1 },
  ]);
  let hoveredControl = $state(-1);
</script>

{#if m?.visible}
    <Card width={lerp(156, 48, wp)} {height} onhover={(h) => (hovered = h)}>
      <div class="art" style:left="{artX}px" style:top="{artY}px" style:width="{artSize}px" style:height="{artSize}px">
        {#if art}<img src={art} alt="" draggable="false" />{/if}
      </div>
      <!-- The text stays put while the shrinking card masks it from the right. -->
      <div class="meta" style:left="{artX + artSize + 8}px" style:top="{artY}px" style:width="{Math.max(0, lerp(156, 48, wp) - artX - artSize - 8 - lerp(12, 8, wp))}px">
        <div class="lines">
          <Marquee text={title} playing={m.playing} />
          <Marquee text={m.subtitle} playing={m.playing} dim />
        </div>
      </div>
      <div
        class="controls"
        style:left="{lerp(40, 14, wp)}px"
        style:top="{lerp(56, 48, hp)}px"
        style:width="{lerp(76, 20, wp)}px"
        style:height="{Math.max(0, height - lerp(64, 48, hp))}px"
        style:pointer-events={revealed ? "auto" : "none"}
      >
        {#each controls as c, i}
          <button
            class="ctl"
            style:left="{lerp(4 + i * 24, 0, wp)}px"
            style:top="{lerp(4, i * 20, hp)}px"
            disabled={!c.ok}
            onpointerenter={() => (hoveredControl = i)}
            onpointerleave={() => (hoveredControl = -1)}
            onclick={() => c.run().catch(console.warn)}
          >
            <Icon
              src={hoveredControl === i ? c.hover : c.icon}
              width={20}
              height={20}
              opacity={c.ok ? (hoveredControl === i ? 1 : c.rest) : 0.35}
            />
          </button>
        {/each}
      </div>
    </Card>
{/if}

<style>
  .art {
    position: absolute;
    border-radius: 4px;
    overflow: hidden;
    background: var(--sidebar-border);
  }
  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .meta {
    position: absolute;
    height: 38px;
    overflow: hidden;
  }
  .lines {
    width: 84px;
    font-weight: 500;
  }
  .controls {
    position: absolute;
    overflow: hidden;
  }
  .ctl {
    position: absolute;
    width: 20px;
    height: 20px;
    color: var(--sidebar-foreground);
  }
  .ctl:disabled {
    cursor: default;
  }
</style>
